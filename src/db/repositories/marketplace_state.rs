//! 市场状态机的纯函数迁移表。
//!
//! 这里只描述「哪个动作允许从哪个状态发起」，实际写入仍由
//! [`SkillRepository`](super::skill::SkillRepository) 的条件 UPDATE / 事务完成。
//! 把迁移规则集中在一处，便于用表驱动测试覆盖所有允许与拒绝组合。

/// `skills.marketplace_status` 的已知取值（含 NULL 与未知值）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketplaceState {
    /// `marketplace_status IS NULL`（从未提交市场）。
    None,
    PendingReview,
    Listed,
    Rejected,
    PendingDelist,
    Delisted,
    Unlisted,
    PendingUpdate,
    /// 数据库中存在但本模块未识别的值。
    Unknown,
}

impl MarketplaceState {
    pub fn from_db(value: Option<&str>) -> Self {
        match value {
            None => Self::None,
            Some("pending_review") => Self::PendingReview,
            Some("listed") => Self::Listed,
            Some("rejected") => Self::Rejected,
            Some("pending_delist") => Self::PendingDelist,
            Some("delisted") => Self::Delisted,
            Some("unlisted") => Self::Unlisted,
            Some("pending_update") => Self::PendingUpdate,
            Some(_) => Self::Unknown,
        }
    }

    /// 全量状态，供表驱动测试使用。
    pub const ALL: [MarketplaceState; 9] = [
        Self::None,
        Self::PendingReview,
        Self::Listed,
        Self::Rejected,
        Self::PendingDelist,
        Self::Delisted,
        Self::Unlisted,
        Self::PendingUpdate,
        Self::Unknown,
    ];
}

/// 从 `draft_content` JSON 中提取需要应用到技能主字段的更新。
///
/// 缺失或类型不符的键表示「不修改该字段」；空字符串是合法内容。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DraftPatch<'a> {
    pub description: Option<&'a str>,
    pub content: Option<&'a str>,
    pub tags: Option<&'a [serde_json::Value]>,
}

impl<'a> DraftPatch<'a> {
    pub fn from_json(draft: &'a serde_json::Value) -> Self {
        Self {
            description: draft.get("description").and_then(|v| v.as_str()),
            content: draft.get("content").and_then(|v| v.as_str()),
            tags: draft
                .get("tags")
                .and_then(|v| v.as_array())
                .map(Vec::as_slice),
        }
    }

    /// 草稿中的标签名，忽略非字符串元素。
    pub fn tag_names(&self) -> impl Iterator<Item = &str> {
        self.tags.into_iter().flatten().filter_map(|v| v.as_str())
    }
}

/// 市场状态机动作（与 repository 的迁移方法一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketplaceAction {
    Submit,
    Approve,
    Reject,
    RequestDelist,
    ApproveDelist,
    RejectDelist,
    Delist,
    Relist,
    BeginUpdate,
    ApproveUpdate,
    DiscardUpdate,
}

impl MarketplaceAction {
    pub const ALL: [MarketplaceAction; 11] = [
        Self::Submit,
        Self::Approve,
        Self::Reject,
        Self::RequestDelist,
        Self::ApproveDelist,
        Self::RejectDelist,
        Self::Delist,
        Self::Relist,
        Self::BeginUpdate,
        Self::ApproveUpdate,
        Self::DiscardUpdate,
    ];

    /// 该动作允许的起始状态。未知状态永远不允许。
    pub fn allowed_from(self) -> &'static [MarketplaceState] {
        use MarketplaceState::*;
        match self {
            Self::Submit => &[None, Rejected, Delisted, Unlisted],
            Self::Approve => &[PendingReview],
            Self::Reject => &[PendingReview],
            Self::RequestDelist => &[Listed],
            Self::ApproveDelist => &[PendingDelist],
            Self::RejectDelist => &[PendingDelist],
            Self::Delist => &[Listed],
            Self::Relist => &[Delisted, Unlisted],
            Self::BeginUpdate => &[Listed, PendingUpdate],
            Self::ApproveUpdate => &[PendingUpdate],
            Self::DiscardUpdate => &[PendingUpdate],
        }
    }

    pub fn allows(self, state: MarketplaceState) -> bool {
        self.allowed_from().contains(&state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MarketplaceAction as A;
    use MarketplaceState as S;

    /// 独立写出的完整迁移矩阵（行 = 动作，列 = 起始状态）。
    ///
    /// 该表与 `allowed_from` 分开维护，故意重复，以便表本身被改动时
    /// 能发现状态机规则的变化；若产品规则调整，请同时更新两侧。
    fn expected_matrix(action: A) -> [bool; 9] {
        // 列顺序与 MarketplaceState::ALL 一致：
        // None, PendingReview, Listed, Rejected, PendingDelist, Delisted, Unlisted, PendingUpdate, Unknown
        match action {
            A::Submit => [true, false, false, true, false, true, true, false, false],
            A::Approve => [false, true, false, false, false, false, false, false, false],
            A::Reject => [false, true, false, false, false, false, false, false, false],
            A::RequestDelist => [false, false, true, false, false, false, false, false, false],
            A::ApproveDelist => [false, false, false, false, true, false, false, false, false],
            A::RejectDelist => [false, false, false, false, true, false, false, false, false],
            A::Delist => [false, false, true, false, false, false, false, false, false],
            A::Relist => [false, false, false, false, false, true, true, false, false],
            A::BeginUpdate => [false, false, true, false, false, false, false, true, false],
            A::ApproveUpdate => [false, false, false, false, false, false, false, true, false],
            A::DiscardUpdate => [false, false, false, false, false, false, false, true, false],
        }
    }

    #[test]
    fn full_transition_matrix_matches_spec() {
        for action in A::ALL {
            let expected = expected_matrix(action);
            for (index, state) in S::ALL.iter().enumerate() {
                assert_eq!(
                    action.allows(*state),
                    expected[index],
                    "action {:?} from state {:?}",
                    action,
                    state
                );
            }
        }
    }

    #[test]
    fn rejects_unknown_and_unlisted_transitions() {
        assert!(!A::Approve.allows(S::Unknown));
        assert!(!A::Approve.allows(S::None));
        assert!(!A::Delist.allows(S::PendingDelist));
        assert!(!A::ApproveUpdate.allows(S::Listed));
        assert!(!A::Relist.allows(S::Listed));
        // 并发下重复动作必须被拒绝。
        assert!(!A::Approve.allows(S::Listed));
        assert!(!A::Submit.allows(S::PendingReview));
    }

    #[test]
    fn draft_patch_applies_content_and_ignores_missing_fields() {
        let draft = serde_json::json!({
            "description": "new desc",
            "content": "# new body",
            "tags": ["a", 1, "b"],
        });
        let patch = DraftPatch::from_json(&draft);
        assert_eq!(patch.description, Some("new desc"));
        assert_eq!(patch.content, Some("# new body"));
        assert_eq!(patch.tag_names().collect::<Vec<_>>(), vec!["a", "b"]);

        let desc_only = serde_json::json!({ "description": "x" });
        let patch = DraftPatch::from_json(&desc_only);
        assert_eq!(patch.description, Some("x"));
        assert_eq!(patch.content, None, "缺失 content 时不得覆写正文");
        assert!(patch.tags.is_none(), "缺失 tags 时不得重建标签");

        let empty_content = serde_json::json!({ "content": "" });
        assert_eq!(
            DraftPatch::from_json(&empty_content).content,
            Some(""),
            "空字符串是合法正文，必须应用"
        );

        let wrong_type = serde_json::json!({ "content": 42 });
        assert_eq!(
            DraftPatch::from_json(&wrong_type).content,
            None,
            "类型不符视为未提供"
        );
    }

    #[test]
    fn db_strings_map_to_states() {
        assert_eq!(S::from_db(None), S::None);
        assert_eq!(S::from_db(Some("listed")), S::Listed);
        assert_eq!(S::from_db(Some("unlisted")), S::Unlisted);
        assert_eq!(S::from_db(Some("bogus")), S::Unknown);
    }
}
