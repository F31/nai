# chat-decision-validation Specification

## Purpose
为直播对话的模型决策约定精确的合法 JSON 形状，在播报前按既有契约校验并拒绝语法、动作字段或文本不合规范的响应；失败按类别诊断，不自动重试也不在界面泄露原始内容。

## Requirements

### Requirement: Contract-bound chat decisions
The workbench SHALL describe exact allowed JSON shapes and reject invalid responses before speech without retrying or disclosing raw content.
#### Scenario: Unsupported or ambiguous payload
- **WHEN** JSON syntax, action fields, or reply text violate the decision contract
- **THEN** no reply candidate is produced and the diagnostic identifies the class of failure
#### Scenario: Business reference
- **WHEN** a business index is outside 0 through 15 or absent from the supplied questions
- **THEN** the workbench rejects the index and never uses it for an answer
#### Scenario: No matching material
- **WHEN** a business decision has an explicit null index in business-enabled context
- **THEN** the no-material route remains available without invented facts
