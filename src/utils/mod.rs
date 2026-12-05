//! 工具模块

pub mod cli_token;
pub mod rate_limiter;
pub mod secrets;
pub mod weight;

pub use rate_limiter::*;
pub use weight::*;

/// 将字符串转换为 URL 友好的 ASCII slug
///
/// 策略：仅保留 ASCII 字母与数字（转小写）；其他字符（空格、标点、中文等
/// 非 ASCII 字符）一律视为分隔符，连续分隔符折叠为单个 `-`，并去掉首尾 `-`。
/// 例如: "My Tenant Name" -> "my-tenant-name"。
///
/// 纯非 ASCII 输入（如纯中文）会得到空字符串，调用方需提供回退值。
pub fn slugify(text: &str) -> String {
    text.to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<&str>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_slugify_basic() {
        assert_eq!(slugify("My Tenant"), "my-tenant");
    }

    #[test]
    fn test_slugify_with_special_chars() {
        assert_eq!(slugify("Acme Corp!"), "acme-corp");
    }

    #[test]
    fn test_slugify_already_slug() {
        assert_eq!(slugify("already-slug"), "already-slug");
    }

    #[test]
    fn test_slugify_chinese() {
        // ASCII-only 策略：非 ASCII 字符作为分隔符并折叠，纯中文输入得到空串。
        assert_eq!(slugify("我的租户"), "");
        // 中英文混合时只保留 ASCII 部分。
        assert_eq!(slugify("我的 Acme 租户"), "acme");
    }
}
