---
name: review
description: 代码审查和设计评审，支持 PR Diff、架构分析、安全检查
tags: [review, code, security, architecture, pr]
version: 1.0.0
author: system
created: 2026-04-20
---

# Review Skill

## 简介

对代码变更、设计文档、PR Diff 进行系统性审查。识别潜在问题、安全漏洞、架构缺陷。

## 触发条件

当需要以下操作时使用此 Skill：
- Code Review（代码审查）
- PR Diff 分析
- 设计文档评审
- 架构审查
- 安全检查
- 性能分析

## 执行流程

### 1. 收集信息

```typescript
import { Reviewer } from '@/review'

const reviewer = new Reviewer()

// 设置评审上下文
reviewer.setContext({
  type: 'pr',           // 'pr' | 'code' | 'design' | 'architecture'
  language: 'typescript',
  framework: 'react',
})
```

### 2. 分析变更

```typescript
// PR Diff 分析
const result = await reviewer.analyze({
  diff: `
    - const foo = 1;
    + const foo = 2;
  `,
  files: ['src/index.ts'],
})

console.log(result.score)      // 1-10 分
console.log(result.issues)     // 发现的问题
console.log(result.suggestions) // 改进建议
```

### 3. 获取报告

```typescript
const report = reviewer.generateReport({
  format: 'markdown',  // 'markdown' | 'json' | 'html'
  includeCode: true,
})

console.log(report)
// ### Code Review Report
// ...
```

## 输入

| 参数 | 类型 | 必填 | 说明 |
|------|------|------|------|
| type | string | 是 | 评审类型 |
| content | string | 是 | 代码或 Diff 内容 |
| context | object | 否 | 上下文信息 |
| rules | string[] | 否 | 启用的检查规则 |

## 输出

| 字段 | 类型 | 说明 |
|------|------|------|
| score | number | 综合评分 1-10 |
| issues | Issue[] | 发现的问题 |
| suggestions | Suggestion[] | 改进建议 |
| summary | string | 简要总结 |

### Issue 结构

```typescript
interface Issue {
  severity: 'critical' | 'high' | 'medium' | 'low'
  category: 'security' | 'performance' | 'maintainability' | 'style'
  location: { file: string; line: number }
  message: string
  rule: string
  fix?: string
}
```

## 示例

### PR Code Review

```yaml
input:
  type: pr
  content: |
    diff --git a/src/index.ts b/src/index.ts
    index 1234567..abcdefg 100644
    --- a/src/index.ts
    +++ b/src/index.ts
    @@ -1,5 +1,7 @@
     import { foo } from './foo';
    +import { bar } from './bar';

     export function test() {
    -  return foo();
    +  const a = foo();
    +  const b = bar();
    +  return a + b;
     }
output:
  score: 8
  issues:
    - severity: low
      category: style
      message: "考虑使用 const 默认"
      rule: prefer-const
  summary: "PR 整体质量良好，主要变更合理"
```

### 安全检查

```yaml
input:
  type: security
  content: |
    const query = `SELECT * FROM users WHERE id = ${userId}`;
output:
  score: 2
  issues:
    - severity: critical
      category: security
      message: "SQL 注入漏洞"
      rule: sql-injection
      fix: "使用参数化查询"
```

## 检查规则

### 代码质量

| 规则 | 说明 | 严重程度 |
|------|------|----------|
| no-any | 避免使用 any 类型 | medium |
| prefer-const | 优先使用 const | low |
| max-lines | 文件最大行数 | low |
| cognitive-complexity | 认知复杂度 | medium |

### 安全

| 规则 | 说明 | 严重程度 |
|------|------|----------|
| sql-injection | SQL 注入 | critical |
| xss | XSS 漏洞 | critical |
| hardcoded-secret | 硬编码密钥 | critical |
| insecure-random | 不安全的随机数 | high |

### 性能

| 规则 | 说明 | 严重程度 |
|------|------|----------|
| nested-loop | 嵌套循环 | medium |
| repeated-calculation | 重复计算 | low |

## 最佳实践

1. **设置上下文**
   ```typescript
   reviewer.setContext({
     type: 'pr',
     language: 'typescript',
     framework: 'react',
     complexity: 'medium',  // 'low' | 'medium' | 'high'
     domain: 'frontend',
   })
   ```

2. **自定义规则**
   ```typescript
   reviewer.addRules([
     { name: 'no-console', severity: 'warning' },
     { name: 'max-file-lines', limit: 500 },
   ])
   ```

3. **忽略文件**
   ```typescript
   reviewer.ignoreFiles([
     '*.test.ts',
     '**/generated/**',
     'node_modules/**',
   ])
   ```

4. **增量审查**
   ```typescript
   // 只审查变更部分
   const result = await reviewer.analyzeIncremental({
     diff: '...',
     baseReview: previousReview,
   })
   ```

## 集成

### GitHub PR

```typescript
const result = await reviewer.analyzeGitHubPR({
  owner: 'org',
  repo: 'project',
  prNumber: 123,
})
```

### GitLab MR

```typescript
const result = await reviewer.analyzeGitLabMR({
  projectId: 'group/project',
  mrIid: 456,
})
```

## 依赖

- TypeScript 5.x
- Node.js 18+

## 版本历史

- 1.0.0 (2026-04-20): 初始版本

---

**贡献者**：system
**许可证**：MIT
