# Noesis 0.1 grammar

Files are UTF-8. Declarations appear in the order below. Whitespace separates words. Braces group declarations. A hash outside a quoted string starts a comment to the end of the line. There are no statement terminators.

```ebnf
program    = "familiar" name "{" "intent" string
             input+ belief* "propose" "assess" "when" predicate
             "sandbox" "wasm" check+ view "}" EOF
input      = "input" name ":" ("bool" | "int")
belief     = "belief" name "=" predicate
check      = "check" string "=" predicate
view       = "view" string "{" ("show" name string)+ "}"
predicate  = expression
expression = primary | "not" expression | expression operator expression
primary    = name | integer | "true" | "false" | "(" expression ")"
operator   = "and" | "or" | "==" | "!=" | "<" | ">" | "<=" | ">="
```

The precedence table resolves expression ambiguity. The highest precedence comes first. Binary operators associate to the left.

| Operator | Input | Result |
| --- | --- | --- |
| `not` | Boolean | Boolean |
| `< <= > >=` | Two integers | Boolean |
| `== !=` | Two values of the same type | Boolean |
| `and` | Two booleans | Boolean |
| `or` | Two booleans | Boolean |

Every predicate must produce a boolean. Use `not (total == 0)` to negate a comparison. Both sides of boolean expressions are pure and evaluated eagerly. An input or an earlier belief can be referenced by name. There is no recursion, implicit type conversion, string computation, user-defined function, loop, import, embedded JavaScript, or field access.

## Validation

- A name starts with an ASCII letter and continues with ASCII letters, digits or underscores. Maximum 48 characters. Keywords and the names `constructor` and `prototype` are reserved.
- Labels use JSON double-quoted strings. They must contain visible text and be at most 120 UTF-16 code units. Control characters, Unicode formatting characters, line separators and unpaired surrogates are rejected.
- Integers are decimal in the range 0 through 2,147,483,647. Report values must be JSON numbers representing integers in that range. Booleans use JSON `true` and `false`.
- Source is capped at 32 KiB and 2,048 tokens. An expression has at most 128 tokens and parser nesting depth 32. The limits are 32 inputs, 32 beliefs, 32 checks and 12 displayed fields.
- Inputs and beliefs share one namespace. Check labels are unique. A view cannot repeat a field or label.
- Reports have exactly `revision` and `facts`. A revision is an opaque label up to 80 ASCII characters, beginning with a letter or digit. Subsequent characters may also include dots, underscores, slashes and hyphens. The exact facts must match the input declarations. Standard JSON parsing applies, so supply each key only once.

## Worked trace

For [the patch program](../examples/patch.noe), the report has 12 passed out of 12. `complete` evaluates to true. `flaky` is zero, so `stable` is true. The guard `total > 0` permits an assessment proposal. The host must still grant it.

Change only `passed` to 11. `complete` becomes false, while `stable` and the proposal remain unchanged. The emitted checks then yield false, true and true. A recording of this run can be compared with the original using `compare`.

The compiler emits a dependency list for each belief, condition and check. Dependencies name referenced declarations. They are useful for inspection, and they make no claim about neural mechanisms.

## Diagnostics and embedding

Line and column are one-based. Columns and label lengths count UTF-16 code units, while the source limit counts exact UTF-8 bytes before CRLF normalization. Source hashes preserve the submitted line endings. Each compiled predicate records its first line, a token-spaced rule and first-use ordered dependencies. Binding orders facts by input declaration. The assignment of authority always belongs to the host. See the [typed SDK example](../README.md#embedding).

## Analysis policy version 1

Analysis accepts a separate JSON policy. Programs and receipts retain their existing grammar and engine identity. The following policy uses the patch program's inputs.

```json
{
  "version": 1,
  "assumptions": [{ "name": "Possible counts", "rule": "passed <= total" }],
  "invariants": [{ "name": "No flaky tests on pass", "rule": "flaky == 0" }]
}
```

A supplied policy requires integer `version` 1. Each optional array defaults to empty and holds up to 16 objects with exactly `name` and `rule`. Unknown fields are errors. Names follow label restrictions and must be unique across both lists. A rule contains one complete Boolean predicate up to 2,048 UTF-8 bytes with the same tokens, expression limits, precedence and type rules as the program. Control and formatting characters other than tabs and line breaks are errors, including inside comments, because reports repeat the rule. Only declared inputs are in scope. Beliefs, outcomes and view labels are unavailable. The name `passed` in this example denotes a count. A policy expression diagnostic identifies the list, zero-based index and name, with locations relative to the predicate when available.

Assumptions are conjoined for both programs. Each invariant is a separate obligation on accepted candidate reports. Analysis can compare programs with differently ordered declarations if the input names and types match exactly. A policy never changes which reports the runtime binds. See the [worked examples](ANALYSIS.md).

## Regression expectations

[Project version 1](PROJECT_FORMAT.md) embeds unchanged program source and evidence. Each named case asserts at least one of the guard value (`eligible`), selected beliefs, selected checks or the hypothetical outcome. A false guard gives `skipped`. Otherwise all checks must hold for `passed`, and a false check yields `failed`. A case may assert an individual predicate even if the guard is false. These predicate values describe the supplied facts. They carry no execution authority. Assumptions constrain formal queries only. Tests still evaluate explicit evidence outside the assumed domain.
