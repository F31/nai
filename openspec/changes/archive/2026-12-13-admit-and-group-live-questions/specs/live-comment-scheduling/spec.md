## ADDED Requirements
### Requirement: Smart question admission
The direct smart inbox SHALL allow an explicit eligible question to replace only a recent unreviewed ordinary comment at capacity, preserving queue bounds and existing output gates.
#### Scenario: Protected queue
- **WHEN** all slots are protected, aged, social or questions
- **THEN** the new question does not displace them
#### Scenario: Eligible victim
- **WHEN** an unblocked question arrives at capacity with a fresh ordinary comment
- **THEN** the newest eligible ordinary comment yields and its row indicates displacement
### Requirement: Conservative live question grouping
The inbox SHALL group equivalent pending questions within the same stream scope and short time window without assigning a reply to the grouped viewer.
#### Scenario: Equivalent questions
- **WHEN** two viewers ask the same pending question with different trailing question marks
- **THEN** one question remains eligible and the other is visibly grouped without extending the deadline
#### Scenario: Distinct questions
- **WHEN** questions differ in numbers, negation or stream scope
- **THEN** they are not grouped
