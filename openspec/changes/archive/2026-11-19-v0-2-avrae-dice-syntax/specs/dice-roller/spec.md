# Spec Delta

## MODIFIED Requirements

### Requirement: Parse and evaluate standard dice expressions with modifiers
The system SHALL parse and evaluate Avrae (`d20`-style) dice expressions supporting integer arithmetic (`+`, `-`, `*`, `/`, `//`, `%`), parenthesized grouping `(...)`, unary `+`/`-`, inline `[tag]` annotations, trailing `# ...` comments, and bounds validation (including division or modulo by zero) while reporting individual rolled dice and the final total.

#### Scenario: Rolling arithmetic expressions with annotations and comments
- **WHEN** the user evaluates `(2d4 [fire] + 3) * 2 - 11 // 4 + 7 % 4 # fire spell`
- **THEN** the system strips the trailing `#` comment, ignores inline `[fire]` tags during evaluation, evaluates integer arithmetic and floor division (`//`) with standard precedence, and returns the exact total alongside all rolled dice

#### Scenario: Rejecting malformed dice expressions
- **WHEN** the user submits an empty string, zero-sided die such as `1d0`, division by zero such as `1d20/0`, unclosed `[tag]` annotation, or invalid syntax
- **THEN** the system returns a descriptive parse or bounds error without panicking

### Requirement: Support keep-highest and keep-lowest selection
The system SHALL evaluate chained Avrae die modifiers left-to-right on `NdS` terms, including keep/drop (`kN`/`khN`, `klN`, `dhN`, `dlN`, `k<sel>`, `p<sel>`), rerolls (`ro<sel>`, `rr<sel>`), explosions (`e[sel]`, `ra[sel]`), and face clamps (`miN`, `maN`) using selectors (`N`, `<N`, `>N`, `<=N`, `>=N`, `=N`) while reporting kept vs. unkept dice and rejecting infinite `rr`/`e` selectors or invalid bounds.

#### Scenario: Evaluating advantage with keep-highest
- **WHEN** the user evaluates `2d20kh1+5`
- **THEN** the system rolls two d20 values, marks only the highest as kept, and returns a total equal to the kept die plus 5

#### Scenario: Evaluating drop, reroll, explode, and clamp modifiers
- **WHEN** the user evaluates expressions using `4d6dl1`, `6d6k>2p6`, `6d6rr<=2`, `4d6ro<3`, `4d4e`, `3d2ra2`, or `8d6mi3ma4`
- **THEN** the system applies each modifier left-to-right on active dice, keeps historical dropped/rerolled rolls marked unkept, respects safety bounds for infinite rerolls/explosions, and rejects invalid modifier bounds
