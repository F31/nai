# workbench-prototype Specification

## Purpose
Let operators explore a single visual Harness workflow and live controls offline before production implementation, without changing runtime, contracts or certification.

## Requirements

### Requirement: Offline studio prototype
The review prototype SHALL allow local-only exploration of production and Harness decisions.
#### Scenario: Operator walkthrough
- **WHEN** a reviewer configures interaction and submits a sample comment
- **THEN** its simulated disposition is inspectable with no external calls
#### Scenario: Stop
- **WHEN** a reviewer ends local playback
- **THEN** the demo stops and review remains accessible

### Requirement: Autonomous studio walkthrough
The prototype SHALL demonstrate five modes, bounded autonomous choices, story continuity and explicit operator control without connecting to external services.
#### Scenario: Story interrupted
- **WHEN** an operator simulates a question, vote or takeover
- **THEN** the director exposes the next action and resumes the valid storyline only when permitted
#### Scenario: Session boundary
- **WHEN** the user saves settings or ends a session
- **THEN** configuration can be restored locally without restoring live permissions or active output

### Requirement: Independent night studio review
The alternative prototype SHALL preserve the original files and use independent settings.
#### Scenario: Visual comparison
- **WHEN** a reviewer opens the night layout
- **THEN** existing workflows remain accessible without replacing the original HTML or overwriting its preferences
