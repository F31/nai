## ADDED Requirements
### Requirement: Review continuity under bursts
The inbox SHALL retain eligible pending comments through bounded history rotation, without renewing deadlines or admitting overflow.
#### Scenario: History fills
- **WHEN** incoming events exceed the display limit while comments await review
- **THEN** pending questions remain selectable and overflow rows show the capacity reason
#### Scenario: Deduplication and recovery
- **WHEN** repeated IDs and same-viewer repeated comments arrive then existing comments expire
- **THEN** duplicates are not requeued and new comments can enter after expiry
#### Scenario: Coalesced malformed line
- **WHEN** a valid first envelope and a malformed line share a TCP read
- **THEN** count the bad line and continue with subsequent envelopes while still rejecting an invalid first envelope
