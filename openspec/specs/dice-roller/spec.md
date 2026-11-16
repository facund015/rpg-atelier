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
The system SHALL evaluate expressions combining multiple die sizes (such as `d8+d10+d6`) and return every rolled die value alongside any kept/total summary.

#### Scenario: Evaluating a Cortex-style dice pool
- **WHEN** the user evaluates `d8+d10+d6`
- **THEN** the system rolls one d8, one d10, and one d6, reports each individual die size and outcome, and computes the combined sum
