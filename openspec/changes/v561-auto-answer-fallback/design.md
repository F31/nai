## 决策

- 兜底发生在 `advance_smart_review` 的错误收敛点：只有 LLM 不可用类错误
  （LLM_NOT_CONFIGURED / LLM_REQUEST_FAILED / LLM_TIMEOUT / LLM_INPUT_TOO_LARGE）才生成
  拒答候选；FAQ 未命中的语义化状态（需澄清/无资料）保持不变，避免把业务缺口伪装成回答。
- 兜底候选 `conversation=true`，使确认路径跳过 FAQ 复核、直接走设备播报与回执；
  自动播报开启时下一个 tick 自动确认，因此无需人工点按。
- 默认模式改混合，但已保存偏好不迁移：操作员显式选择的业务/闲聊仍生效。
- `speak_refusal` 仅对缺失字段默认 true；已保存的显式 false 保持尊重。
