## ADDED Requirements
### Requirement: Autonomous studio walkthrough
The prototype SHALL demonstrate five modes, bounded autonomous choices, story continuity and explicit operator control without connecting to external services.
#### Scenario: Story interrupted
- **WHEN** an operator simulates a question, vote or takeover
- **THEN** the director exposes the next action and resumes the valid storyline only when permitted
#### Scenario: Session boundary
- **WHEN** the user saves settings or ends a session
- **THEN** configuration can be restored locally without restoring live permissions or active output
