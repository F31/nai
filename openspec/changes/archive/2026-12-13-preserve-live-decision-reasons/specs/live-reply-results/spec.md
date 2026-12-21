## ADDED Requirements
### Requirement: Preserve live review reasons
The inbox SHALL distinguish invalid model output from human referrals and preserve clarification after its deadline.
#### Scenario: Invalid fields
- **WHEN** a model returns extra, missing or duplicate fields
- **THEN** the result is blocked with a field error and no retry or speech
#### Scenario: Clarification expires
- **WHEN** a clarification expires or the operator switches mode
- **THEN** its reason remains visible alongside expiry without renewing eligibility
#### Scenario: Mixed mode
- **WHEN** business routing is enabled
- **THEN** the prompt specifies exact allowed fields for each action without conflicting price instructions
