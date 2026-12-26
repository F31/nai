# live-reply-results Specification

## Purpose
在直播收件列表中区分模型回答、FAQ 回答、转人工拒答播报与模型失败兜底播报，并把结果跟踪到设备结算为止；停止与播放失败如实呈现，不让兜底话术被计作已回答。

## Requirements

### Requirement: Accurate live reply results
The inbox SHALL distinguish model answers, FAQ answers, human referrals with speech and model failure fallback speech.
#### Scenario: Completed fallback
- **WHEN** the device completes a fallback
- **THEN** the list identifies its reason without counting an answer
#### Scenario: Interrupted voice
- **WHEN** playback stops or fails
- **THEN** the list shows stopped or failed regardless of origin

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

### Requirement: Local reviewed avatar replies
The desktop SHALL support opt-in mixed smart review during eligible local prepared playback, without switching to standalone speech.
#### Scenario: Bound review
- **WHEN** the round, epoch or request changes before dispatch
- **THEN** the candidate cannot play in the new context
#### Scenario: Confirmation
- **WHEN** the host receives a matching answer event with complete positive samples
- **THEN** only that ticket can report successful playback
#### Scenario: Disable
- **WHEN** automatic output is disabled
- **THEN** outstanding automatic video permission is revoked

### Requirement: Bounded Lite weight loading
The Lite worker SHALL scope weight loading to its own initialization and fail visibly on loader errors.
#### Scenario: Initialization ends
- **WHEN** initialization succeeds or throws
- **THEN** the original upstream loader is restored

### Requirement: Local interrupted playback evidence
A local failed sentence report SHALL preserve the last accepted device playback position separately from completion.
#### Scenario: Stop after playback starts
- **WHEN** playback is interrupted after a positive accepted clock
- **THEN** the local report retains positive progress and the host reports stopped without claiming completion

### Requirement: Desktop receipt verification
The desktop SHALL expose incoming direct chat in its serialized inbox with automatic output off.
#### Scenario: Passive receiver
- **WHEN** a connected real stream delivers a chat
- **THEN** the desktop snapshot includes its display data without requiring model or playback activation
