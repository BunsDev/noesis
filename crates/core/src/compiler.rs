use crate::{
    Diagnostic, Result,
    language::{Expr, Op, Program, Scalar},
};
use wasm_encoder::{
    CodeSection, ExportKind, ExportSection, Function, FunctionSection, Instruction, Module,
    TypeSection, ValType,
};
use wasmi::{Config, Engine, Instance, Linker, Store, Val};

fn emit(f: &mut Function, expr: &Expr) {
    use Instruction::*;
    let instruction = match expr {
        Expr::Const { value, .. } => I32Const(value.raw()),
        Expr::Ref { index, .. } => LocalGet(*index as u32),
        Expr::Not { arg, .. } => {
            emit(f, arg);
            I32Eqz
        }
        Expr::Binary {
            op, left, right, ..
        } => {
            emit(f, left);
            emit(f, right);
            match op {
                Op::And => I32And,
                Op::Or => I32Or,
                Op::Eq => I32Eq,
                Op::Ne => I32Ne,
                Op::Lt => I32LtS,
                Op::Gt => I32GtS,
                Op::Le => I32LeS,
                Op::Ge => I32GeS,
            }
        }
    };
    f.instruction(&instruction);
}

/// Only scalar parameters and one function per parsed check. No user-supplied Wasm.
pub fn compile(program: &Program) -> Vec<u8> {
    let mut types = TypeSection::new();
    let count = program.inputs.len() + program.beliefs.len();
    types
        .ty()
        .function(std::iter::repeat_n(ValType::I32, count), [ValType::I32]);
    let mut functions = FunctionSection::new();
    let mut exports = ExportSection::new();
    let mut code = CodeSection::new();
    for (i, check) in program.checks.iter().enumerate() {
        functions.function(0);
        exports.export(&format!("check{i}"), ExportKind::Func, i as u32);
        let mut f = Function::new([]);
        emit(&mut f, &check.predicate.node);
        f.instruction(&Instruction::End);
        code.function(&f);
    }
    let mut m = Module::new();
    m.section(&types)
        .section(&functions)
        .section(&exports)
        .section(&code);
    m.finish()
}
pub struct Worker {
    pub bytes: Vec<u8>,
    store: Store<()>,
    instance: Instance,
    count: usize,
}

pub(crate) struct Validated {
    bytes: Vec<u8>,
    module: wasmi::Module,
    count: usize,
}

fn validation(e: wasmi::Error) -> Diagnostic {
    Diagnostic::new("wasm validation", e)
}

impl Validated {
    pub(crate) fn new(program: &Program) -> Result<Self> {
        let bytes = compile(program);
        let engine = Engine::new(Config::default().consume_fuel(true));
        let module = wasmi::Module::new(&engine, &bytes[..]).map_err(validation)?;
        if module.imports().len() != 0 {
            return Err(Diagnostic::new("wasm validation", "Imports forbidden"));
        }
        Ok(Self {
            bytes,
            module,
            count: program.checks.len(),
        })
    }

    pub(crate) fn instantiate(&self) -> Result<Worker> {
        let engine = self.module.engine();
        let mut store = Store::new(engine, ());
        store.set_fuel(100_000).map_err(validation)?;
        let instance = Linker::new(engine)
            .instantiate(&mut store, &self.module)
            .map_err(validation)?
            .ensure_no_start(&mut store)
            .map_err(|e| Diagnostic::new("wasm validation", e))?;
        Ok(Worker {
            bytes: self.bytes.clone(),
            store,
            instance,
            count: self.count,
        })
    }
}

impl Worker {
    pub fn prepare(program: &Program) -> Result<Self> {
        Validated::new(program)?.instantiate()
    }

    pub fn execute(&mut self, values: &[Scalar]) -> Result<Vec<bool>> {
        let args: Vec<_> = values.iter().map(|v| Val::I32(v.raw())).collect();
        (0..self.count)
            .map(|i| {
                let func = self
                    .instance
                    .get_func(&self.store, &format!("check{i}"))
                    .ok_or_else(|| Diagnostic::new("execution", "Missing export"))?;
                let mut result = [Val::I32(-1)];
                func.call(&mut self.store, &args, &mut result)
                    .map_err(|e| Diagnostic::new("execution", e))?;
                match result[0] {
                    Val::I32(0) => Ok(false),
                    Val::I32(1) => Ok(true),
                    _ => Err(Diagnostic::new("execution", "Invalid worker result")),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::parse;
    use proptest::prelude::*;
    const SRC: &str = include_str!("../../../examples/patch.noe");
    fn agree(limit: i32, op: &str, values: &[i32]) {
        let source = SRC.replace(
            "= complete\n",
            &format!("= not (total {op} {limit}) and clean or false\n"),
        );
        let p = parse(&source).unwrap();
        let mut worker = Worker::prepare(&p).unwrap();
        for &n in values {
            use Scalar::*;
            let args = [Int(n), Int(n), Int(0), Bool(true), Bool(false), Bool(true)];
            let actual = worker.execute(&args).unwrap();
            let expected: Vec<_> = p
                .checks
                .iter()
                .map(|c| c.predicate.node.eval(&args) == Bool(true))
                .collect();
            assert_eq!(actual, expected);
        }
    }
    const OPS: [&str; 6] = ["<", ">", "<=", ">=", "==", "!="];
    #[test]
    fn signed_leb() {
        let ns = [0, 1, 63, 64, 127, 128, 255, 8191, 8192, 65535, i32::MAX];
        for op in OPS {
            for n in ns {
                agree(n, op, &ns)
            }
        }
    }
    proptest! {
        #[test]fn generated(limit in 0..=i32::MAX,n in 0..=i32::MAX,op in 0usize..6){
            agree(limit,OPS[op],&[n,limit]);
        }
    }
    #[test]
    fn validates_limits_and_locations() {
        for (n, valid) in [(32, true), (33, false)] {
            assert_eq!(
                parse(&SRC.replace("flaky == 0", &("not ".repeat(n) + "true"))).is_ok(),
                valid
            );
        }
        for (n, valid) in [(60, true), (61, false)] {
            assert_eq!(
                parse(&SRC.replace("Patch review", &"🌸".repeat(n))).is_ok(),
                valid
            );
        }
        let padded = format!("{}{}", SRC, " ".repeat(32768 - SRC.len()));
        assert!(parse(&padded).is_ok());
        assert!(parse(&(padded + " ")).is_err());
        assert_eq!(
            parse("familiar X { intent \"🧪\" @").unwrap_err().column,
            Some(26)
        );
        assert!(parse(&SRC.replace("flaky == 0", &("true and ".repeat(990) + "true"))).is_err());
    }
}
