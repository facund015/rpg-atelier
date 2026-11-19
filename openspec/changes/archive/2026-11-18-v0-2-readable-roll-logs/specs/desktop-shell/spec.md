# Spec Delta

## MODIFIED Requirements

### Requirement: Submit dice rolls and record them in the session log
The application SHALL allow the user to enter a dice expression in an open campaign, view individual rolled dice and totals immediately, persist the roll to the campaign log with a UTC timestamp, display log timestamps converted to the client's local OS timezone, and render roll entries with clear visual hierarchy (action/challenge header, primary total/verdict/effect outcome, styled kept/unkept/excluded die breakdown, and secondary expression details).

#### Scenario: Rolling dice from the session panel
- **WHEN** the user enters `2d20kh1+5` in the active campaign dice input and triggers a roll
- **THEN** the application appends the evaluated roll outcome to the session log, saves it locally, and renders the primary total, kept vs. unkept die breakdown, and expression details in the HUD log
