# dice-roller Specification

## Purpose

Provides system-agnostic dice expression parsing and deterministic/seeded or random roll evaluation supporting standard modifiers, keep-highest/lowest, and heterogeneous dice pools.

## Requirements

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

### Requirement: Evaluate heterogeneous dice pools for pool-based systems
The system SHALL evaluate pool expressions (`pool(<expr>; ...)`) supporting keep-highest or `keep=all` selection, exact (`exclude=V`) or threshold (`exclude_max=V`) face exclusion, extra terms, multi-slot effect dice (`effect=N`), target/margin steps (`margin_step=N`), and four-tier threshold degree resolution (`degree_step=N`, `nat_shift`) while returning a headline-first summary without ASCII sigil wrappers.

#### Scenario: Evaluating a Cortex-style dice pool
- **WHEN** the user evaluates `d8+d10+d6` without pool directives
- **THEN** the system rolls one `d8`, one `d10`, and one `d6`, reports each individual die size and outcome, and computes the combined sum

#### Scenario: Evaluating a dice pool with exclusions and unkept-die reporting
- **WHEN** the user evaluates a pool expression over `d8+d10+d6+d12` with `keep=2`, `exclude=1`, and `effect` enabled
- **THEN** the system excludes any die rolling `1` from both the kept total and effect die list, sums up to two highest remaining dice (breaking face-value ties by keeping smaller die sizes so larger dice remain unkept), reports the largest unkept non-excluded die size (or `d4` when non-excluded dice remain with none unkept), and counts excluded rolls

#### Scenario: Reporting all-excluded pools, extra terms, multi-effect slots, and target margin steps
- **WHEN** a pool expression specifies `all` excluded main dice, OR evaluates `keep=all`, `extra=<expr>`, `effect=2`, and `target=10;margin_step=5` (with optional `tie_wins`)
- **THEN** an all-excluded main pool returns `total = 0`, clears `effect_dice`, fails any `target`, and logs `All Excluded` in the headline; otherwise non-excluded dice sum with kept `extra` terms, pad `effect=N` to `N` slots, beat `target` strictly unless `tie_wins` is set, and step up the primary effect die once per `margin_step` over `target` with `d12+` overflow notation

#### Scenario: Excluding face ranges up to a threshold with exclude_max
- **WHEN** a pool expression includes `exclude_max=2`
- **THEN** any main or extra die rolling `1` or `2` is marked excluded, omitted from kept totals and effect dice, triggers `all_excluded` if every main die is `<= 2`, and formats `Excluded(<=2): <count>` with grouped excluded dice in the summary without `!..!` or `~..~` markers

#### Scenario: Computing four-tier degrees of success with degree_step and natural die shifts
- **WHEN** a pool expression includes `degree_step=10` (with optional `target=T`, `tie_wins`, or `nat_shift`)
- **THEN** the engine classifies outcomes relative to target `T` into `Crit Pass`, `Pass`, `Fail`, or `Crit Fail`, shifts one step up on a kept max face or down on a kept `1` when `nat_shift` is active, sets `beat_target` when degree exceeds failure, and reflects `Crit Pass` and `Crit Fail` in log pass/fail flags
