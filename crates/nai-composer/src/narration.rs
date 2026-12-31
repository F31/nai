//! 纯语音/故事讲稿的计划与分句：游标记录播报位置，回复优先由桌面壳调度。

use nai_studio::narrative_library;

/// 授权内容库当前播报位置的游标，供视图与断点核对使用。
#[derive(Clone, Debug)]
pub struct ProgramCursor {
    pub content_id: String,
    pub round: u32,
}

/// 故事段落播放位置，绑定活跃分支版本与逐句审批通过的段落。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoryCursor {
    pub branch_id: String,
    pub version: u64,
    pub paragraph_index: usize,
    pub sentence_index: usize,
}

/// 讲稿来源：普通文本循环、授权内容库候选或故事已审批段落。
pub enum NarrationSource {
    Plain,
    Program(ProgramCursor),
    Story(StoryCursor),
}

/// 纯语音直播的讲稿播报：按句循环，回复优先，失败即终止并如实记录。
pub struct Narration {
    pub sentences: Vec<String>,
    pub next: usize,
    pub current: Option<usize>,
    pub failure: Option<String>,
    pub source: NarrationSource,
}

pub const NARRATION_SENTENCE_LIMIT: usize = narrative_library::NARRATION_SENTENCE_LIMIT;

pub fn split_narration(text: &str) -> Vec<String> {
    narrative_library::split_sentences(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narration_splits_on_sentence_marks_and_merges_beyond_limit() {
        assert!(split_narration("  \n ").is_empty());
        assert_eq!(split_narration("只有一句"), vec!["只有一句".to_owned()]);
        assert_eq!(
            split_narration("第一句。第二句！第三句?\n\n第四句；"),
            vec![
                "第一句。".to_owned(),
                "第二句！".to_owned(),
                "第三句?".to_owned(),
                "第四句；".to_owned()
            ]
        );
        let long = "句。".repeat(NARRATION_SENTENCE_LIMIT + 2);
        let split = split_narration(&long);
        assert_eq!(split.len(), NARRATION_SENTENCE_LIMIT);
        assert_eq!(split.last().unwrap().chars().count(), 3 * 2);
    }

    #[test]
    fn cursors_keep_branch_and_program_identity() {
        let program = ProgramCursor {
            content_id: "c-1".into(),
            round: 2,
        };
        assert_eq!(program.round, 2);
        let story = StoryCursor {
            branch_id: "b-1".into(),
            version: 3,
            paragraph_index: 1,
            sentence_index: 4,
        };
        assert_eq!(story.clone(), story);
        let narration = Narration {
            sentences: vec!["一句。".into()],
            next: 0,
            current: None,
            failure: None,
            source: NarrationSource::Story(story),
        };
        assert!(matches!(narration.source, NarrationSource::Story(_)));
    }
}
