## ADDED Requirements
### Requirement: Accurate live reply results
The inbox SHALL distinguish model answers, FAQ answers, human referrals with speech and model failure fallback speech.
#### Scenario: Completed fallback
- **WHEN** the device completes a fallback
- **THEN** the list identifies its reason without counting an answer
#### Scenario: Interrupted voice
- **WHEN** playback stops or fails
- **THEN** the list shows stopped or failed regardless of origin
