# live-comment-scheduling Specification

## Purpose
在纯语音直播中按负载安排待审评论：排队过久的评论优先于新问题，放行间隔随积压自适应，并给出等待与终止原因；不超时放行、不绕过审核，也不新增服务、凭据或输出权限。

## Requirements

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

### Requirement: Independent reviewed voice dispatch
The clock SHALL continue checking ready reviewed speech during model waits with one review cycle and one voice task at most.
#### Scenario: Ready answer
- **WHEN** review completes with automatic speech enabled and an idle device
- **THEN** dispatch is checked immediately through existing gates without a full clock sleep
#### Scenario: Stopped or busy
- **WHEN** automatic speech is disabled or voice remains busy
- **THEN** no new voice task starts

### Requirement: Stage observations
The local console SHALL report review and queue durations separately from child voice observations.
#### Scenario: Missing child timing
- **WHEN** a reviewed voice result has no device observation
- **THEN** the console reports the missing duration as unknown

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
