# dice-roller Specification

## Purpose

Provides system-agnostic dice expression parsing and deterministic/seeded or random roll evaluation supporting standard modifiers, keep-highest/lowest, and heterogeneous dice pools.

## Requirements

### Requirement: Parse and evaluate standard dice expressions with modifiers
The system SHALL parse dice expressions of the form `NdS` with optional integer addition or subtraction modifiers and compute individual die results and the final total.

#### Scenario: Rolling standard dice with modifier
- **WHEN** the user evaluates `2d6+3`
- **THEN** the system produces two die values between 1 and 6 inclusive and returns a total equal to their sum plus 3

#### Scenario: Rejecting malformed dice expressions
- **WHEN** the user submits an empty string, zero-sided die such as `1d0`, or invalid syntax
- **THEN** the system returns a descriptive parse error without panicking

### Requirement: Support keep-highest and keep-lowest selection
The system SHALL evaluate keep-highest (`khK`) and keep-lowest (`klK`) selectors on a dice term while reporting both kept and dropped dice.

#### Scenario: Evaluating advantage with keep-highest
- **WHEN** the user evaluates `2d20kh1+5`
- **THEN** the system rolls two d20 values, marks only the highest as kept, and returns a total equal to the kept die plus 5

### Requirement: Evaluate heterogeneous dice pools for pool-based systems
The system SHALL evaluate expressions combining multiple die sizes (including both summed expressions such as `d8+d10+d6` and pool directives supporting keep-highest selection, excluded-face filtering, and largest-remaining die-size reporting) while returning every rolled die outcome and summary.

#### Scenario: Evaluating a Cortex-style dice pool
- **WHEN** the user evaluates `d8+d10+d6` without pool directives
- **THEN** the system rolls one `d8`, one `d10`, and one `d6`, reports each individual die size and outcome, and computes the combined sum

#### Scenario: Evaluating a dice pool with exclusions and unkept-die reporting
- **WHEN** the user evaluates a pool expression over `d8+d10+d6+d12` with keep-highest 2, excluded face `1`, and effect calculation enabled
- **THEN** the system excludes any die rolling `1` from both the kept total and effect die size, sums up to two highest remaining dice (breaking face-value ties by keeping smaller die sizes so larger dice remain unkept), reports the largest unkept non-excluded die size (or `d4` if none remain), and counts excluded rolls
