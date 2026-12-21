## ADDED Requirements
### Requirement: Bounded live comment scheduling
The voice workbench SHALL rank eligible unreviewed comments, age waiting comments ahead of new questions, and adapt review spacing without extending expiry or bypassing review.
#### Scenario: Idle burst
- **WHEN** multiple eligible comments arrive while output is idle
- **THEN** explicit questions get priority with stable ties and a shorter review interval
#### Scenario: Waiting and backpressure
- **WHEN** comments wait ten seconds or playback backs up
- **THEN** older comments take priority and queued speech slows admission up to a hard queue stop
#### Scenario: Operator visibility
- **WHEN** policy blocks a comment or a reviewed candidate expires
- **THEN** the list distinguishes the outcome from a model skip
