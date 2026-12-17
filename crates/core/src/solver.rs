//! One incremental local Z3 process per analysis. Only the typed translator
//! supplies formulas. Requests cannot select an executable or submit SMT.
use std::{
    io::{BufRead, BufReader, Read, Take, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

static ACTIVE: AtomicUsize = AtomicUsize::new(0);
const LIMIT: usize = 8;
const OUTPUT_LIMIT: u64 = 256 * 1024;
type Reply<T> = Result<T, String>;

struct Slot;
impl Drop for Slot {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

// The watchdog owns the child so a blocked pipe write or read cannot
// prevent cancellation. Reap it on every return path, including spawn errors.
// A z3 on PATH can be a wrapper script whose own child holds the pipes open,
// so end the whole group while the unreaped leader still reserves its ID.
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        #[cfg(unix)]
        let _ = rustix::process::kill_process_group(
            rustix::process::Pid::from_child(&self.0),
            rustix::process::Signal::KILL,
        );
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(crate) struct Solver {
    input: ChildStdin,
    output: Take<BufReader<ChildStdout>>,
    stop: mpsc::Sender<()>,
    watchdog: Option<JoinHandle<()>>,
    deadline: Instant,
    prelude: Option<String>,
    _slot: Slot,
}

impl Drop for Solver {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.watchdog.take() {
            let _ = worker.join();
        }
    }
}

impl Solver {
    pub(crate) fn new() -> Reply<Self> {
        let mut command = Command::new("z3");
        command.args(["-in", "-smt2", "-memory:256"]);
        Self::start(command, Duration::from_secs(5))
    }

    pub(crate) fn version() -> String {
        Self::new()
            .and_then(|mut s| s.exchange("(get-info :version)"))
            .ok()
            .and_then(|reply| {
                let v = reply
                    .trim()
                    .strip_prefix("(:version \"")?
                    .strip_suffix("\")")?;
                (v.len() <= 64 && v.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
                    .then(|| format!("Z3 {v}"))
            })
            .unwrap_or_else(|| "unavailable".to_owned())
    }

    fn start(mut command: Command, budget: Duration) -> Reply<Self> {
        ACTIVE
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < LIMIT).then_some(n + 1)
            })
            .map_err(|_| "Local analysis capacity reached. Try again shortly.")?;
        let slot = Slot;
        let deadline = Instant::now() + budget;
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = Process(
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| "Could not start local Z3. Install z3 on PATH and restart Noesis.")?,
        );
        let input = child.0.stdin.take().ok_or("Missing solver input")?;
        let output = BufReader::new(child.0.stdout.take().ok_or("Missing solver output")?)
            .take(OUTPUT_LIMIT);
        let (stop, rx) = mpsc::channel();
        let watchdog = thread::Builder::new()
            .spawn(move || {
                let _ = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
                drop(child);
            })
            .map_err(|_| "Failed to start solver watchdog")?;
        Ok(Self {
            input,
            output,
            stop,
            watchdog: Some(watchdog),
            deadline,
            prelude: None,
            _slot: slot,
        })
    }

    // Delimit each response so parser errors cannot be mistaken for an answer.
    fn exchange(&mut self, script: &str) -> Reply<String> {
        let result = self.communicate(script);
        if Instant::now() >= self.deadline {
            return Err("Local analysis timed out".into());
        }
        if self.output.limit() == 0 {
            return Err("Solver output limit reached".into());
        }
        result.map_err(|_| "Z3 stopped responding or exceeded its resource limits".into())
    }

    fn communicate(&mut self, script: &str) -> std::io::Result<String> {
        writeln!(self.input, "{script}\n(echo \"end\")")?;
        self.input.flush()?;
        let mut response = String::new();
        loop {
            let offset = response.len();
            if self.output.read_line(&mut response)? == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            if response[offset..].trim() == "end" {
                response.truncate(offset);
                return Ok(response);
            }
        }
    }

    pub(crate) fn query(
        &mut self,
        prelude: &str,
        predicate: &str,
        symbols: &[String],
    ) -> Reply<Option<Vec<String>>> {
        match &self.prelude {
            Some(previous) if previous != prelude => return Err("Solver context changed".into()),
            Some(_) => {}
            None => {
                if !self
                    .exchange(&format!("(set-option :timeout 1500)\n{prelude}"))?
                    .trim()
                    .is_empty()
                {
                    return Err("Z3 rejected the problem definition".into());
                }
                self.prelude = Some(prelude.to_owned());
            }
        }
        let status = self.exchange(&format!("(push 1)\n(assert {predicate})\n(check-sat)"))?;
        let result = match status.trim() {
            "unsat" => None,
            "sat" if symbols.is_empty() => Some(Vec::new()),
            "sat" => {
                let model = self.exchange(&format!("(get-value ({}))", symbols.join(" ")))?;
                Some(parse_values(&model, symbols)?)
            }
            "unknown" => return Err("Z3 returned unknown or timed out".into()),
            _ => {
                return Err(
                    "Unexpected Z3 response. Check solver version and resource limits.".into(),
                );
            }
        };
        if !self.exchange("(pop 1)")?.trim().is_empty() {
            return Err("Could not restore Z3 context".into());
        }
        Ok(result)
    }
}

// Only non-negative integers and booleans are in the Noesis input domain.
fn parse_values(model: &str, symbols: &[String]) -> Reply<Vec<String>> {
    let invalid = "Malformed Z3 model";
    let spaced = model.replace('(', " ( ").replace(')', " ) ");
    let mut tokens = spaced.split_whitespace();
    if tokens.next() != Some("(") {
        return Err(invalid.into());
    }
    let mut values = Vec::with_capacity(symbols.len());
    for name in symbols {
        if tokens.next() != Some("(") || tokens.next() != Some(name) {
            return Err(invalid.into());
        }
        let value = tokens.next().ok_or(invalid)?;
        if !(matches!(value, "true" | "false")
            || value.bytes().all(|c| c.is_ascii_digit()) && value.parse::<i32>().is_ok())
            || tokens.next() != Some(")")
        {
            return Err(invalid.into());
        }
        values.push(value.to_owned());
    }
    if tokens.next() != Some(")") || tokens.next().is_some() {
        return Err(invalid.into());
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_and_bounded_values() {
        let names = ["x".to_string(), "y".to_string()];
        assert_eq!(
            parse_values("((x true)\n(y 2147483647))", &names).unwrap(),
            ["true", "2147483647"]
        );
        for bad in [
            "((x 1))",
            "((y true)(x 1))",
            "((x true)(y 2147483648))",
            "((x true)(y -1))",
            "((x true)(y 1)) extra",
        ] {
            assert!(parse_values(bad, &names).is_err());
        }
    }

    #[test]
    fn missing_solver() {
        assert!(
            Solver::start(
                Command::new("/nonexistent/noesis-z3"),
                Duration::from_secs(1)
            )
            .is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn stuck_solver_and_flood_are_bounded() {
        let mut cmd = Command::new("sleep");
        cmd.arg("30");
        let mut solver = Solver::start(cmd, Duration::from_millis(100)).unwrap();
        assert!(
            solver
                .query("", "true", &[])
                .unwrap_err()
                .contains("timed out")
        );
        let mut solver = Solver::start(Command::new("yes"), Duration::from_secs(3)).unwrap();
        assert!(
            solver
                .query("", "true", &[])
                .unwrap_err()
                .contains("output limit")
        );
    }

    #[cfg(unix)]
    #[test]
    fn wrapper_script_descendants_are_bounded() {
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 20; true"]);
        let started = Instant::now();
        let mut solver = Solver::start(command, Duration::from_millis(200)).unwrap();
        assert!(
            solver
                .query("", "true", &[])
                .unwrap_err()
                .contains("timed out")
        );
        drop(solver);
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[cfg(unix)]
    #[test]
    fn inconclusive_and_mixed_answers_are_errors() {
        for reply in ["unknown", "error\nunsat"] {
            let mut command = Command::new("sh");
            command
                .args([
                    "-c",
                    r#"while read -r line; do
                case "$line" in
                    '(check-sat)') echo "$ANSWER";;
                    '(echo "end")') echo end;;
                esac
            done"#,
                ])
                .env("ANSWER", reply);
            let mut solver = Solver::start(command, Duration::from_secs(2)).unwrap();
            let err = solver.query("", "true", &[]).unwrap_err();
            assert!(err.contains(if reply == "unknown" {
                "unknown"
            } else {
                "Unexpected"
            }));
        }
    }

    #[test]
    #[ignore = "requires local Z3"]
    fn incremental_queries_are_independent() {
        let mut solver = Solver::new().unwrap();
        let pre = "(set-logic QF_LIA)\n(declare-const x Int)\n(assert (>= x 1))";
        assert_eq!(solver.query(pre, "(< x 1)", &[]).unwrap(), None);
        assert_eq!(
            solver
                .query(pre, "(= x 4)", &["x".into()])
                .unwrap()
                .unwrap(),
            ["4"]
        );
        assert!(solver.query(pre, "(= x bad)", &[]).is_err());
    }
}
