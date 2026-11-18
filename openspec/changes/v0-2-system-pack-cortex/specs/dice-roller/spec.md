## MODIFIED Requirements

### Requirement: Evaluate heterogeneous dice pools for pool-based systems
The system SHALL evaluate expressions combining multiple die sizes (including both summed expressions such as `d8+d10+d6` and pool directives supporting keep-highest selection, excluded-face filtering, and largest-remaining die-size reporting) while returning every rolled die outcome and summary.

#### Scenario: Evaluating a Cortex-style dice pool
- **WHEN** the user evaluates `d8+d10+d6` without pool directives
- **THEN** the system rolls one `d8`, one `d10`, and one `d6`, reports each individual die size and outcome, and computes the combined sum

#### Scenario: Evaluating a dice pool with exclusions and unkept-die reporting
- **WHEN** the user evaluates a pool expression over `d8+d10+d6+d12` with keep-highest 2, excluded face `1`, and effect calculation enabled
- **THEN** the system excludes any die rolling `1` from both the kept total and effect die size, sums up to two highest remaining dice (breaking face-value ties by keeping smaller die sizes so larger dice remain unkept), reports the largest unkept non-excluded die size (or `d4` if none remain), and counts excluded rolls
