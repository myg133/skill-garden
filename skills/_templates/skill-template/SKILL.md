---
name: {{skill-name}}
description: 简短描述这个 Skill 做什么（1-2句话）
tags: [tag1, tag2, tag3]
version: 1.0.0
author: {{author}}
created: {{YYYY-MM-DD}}
---

# {{Skill Name}}

## 简介

详细描述这个 Skill 的功能和用途。说明它在什么场景下使用，解决什么问题。

## 触发条件

什么时候应该使用这个 Skill？

- 场景1：xxx
- 场景2：xxx
- 场景3：xxx

## 执行流程

### 1. 初始化

```typescript
import { SkillClass } from '@/skills/{{skill-name}}'

const skill = new SkillClass()
```

### 2. 配置

```typescript
skill.configure({
  option1: 'value1',
  option2: 'value2',
})
```

### 3. 执行

```typescript
const result = await skill.execute({
  param1: 'input1',
  param2: 'input2',
})
```

### 4. 处理结果

```typescript
console.log(result)
// {
//   success: true,
//   data: ...
// }
```

## 输入

| 参数 | 类型 | 必填 | 默认值 | 说明 |
|------|------|------|--------|------|
| param1 | string | 是 | - | 参数1说明 |
| param2 | number | 否 | 10 | 参数2说明 |
| param3 | boolean | 否 | false | 参数3说明 |

## 输出

| 字段 | 类型 | 说明 |
|------|------|------|
| success | boolean | 操作是否成功 |
| data | any | 返回数据 |
| error | string | 错误信息（失败时） |

## 示例

### 基本使用

```yaml
input:
  param1: value1
  param2: 100
output:
  success: true
  data:
    result: "..."
```

### 高级用法

```yaml
input:
  param1: value1
  param2: 200
  param3: true
output:
  success: true
  data:
    result: "..."
    metadata:
      processed: true
      timestamp: "2026-04-20T00:00:00Z"
```

## 最佳实践

1. **错误处理**
   ```typescript
   try {
     const result = await skill.execute(input)
   } catch (error) {
     if (error instanceof SkillError) {
       console.error('Skill error:', error.message)
     }
   }
   ```

2. **资源清理**
   ```typescript
   const resource = await skill.acquireResource()
   try {
     // 使用资源
   } finally {
     await skill.releaseResource(resource)
   }
   ```

3. **超时处理**
   ```typescript
   const result = await skill.execute(input, {
     timeout: 30000,
     retries: 3,
   })
   ```

## 限制

- 最大并发数：10
- 超时时间：60秒
- 文件大小限制：10MB

## 常见问题

### Q: 如何处理超时？

A: 设置合理的超时时间，并在超时时进行重试或降级处理。

### Q: 是否支持流式输出？

A: 是的，通过设置 `stream: true` 启用流式输出。

## 版本历史

- 1.0.0 ({{YYYY-MM-DD}}): 初始版本

---

**贡献者**：{{author}}
**许可证**：MIT
**维护者**：{{author}}
