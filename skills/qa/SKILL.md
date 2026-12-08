---
name: qa
description: 质量保证测试，支持功能测试、回归测试、端到端测试
tags: [qa, testing, e2e, regression, automation]
version: 1.0.0
author: system
created: 2026-04-20
---

# QA Skill

## 简介

系统性 QA 测试，支持功能测试、回归测试、端到端测试。自动检测 Bug 并生成测试报告。

## 触发条件

当需要以下操作时使用此 Skill：
- 功能测试（Feature Testing）
- 回归测试（Regression Testing）
- 端到端测试（E2E Testing）
- 冒烟测试（Smoke Testing）
- 集成测试（Integration Testing）

## 执行流程

### 1. 初始化测试环境

```typescript
import { QATester } from '@/qa'

const tester = new QATester({
  baseUrl: 'https://staging.example.com',
  browser: 'chromium',
  timeout: 30000,
})
```

### 2. 定义测试用例

```typescript
// 定义测试套件
tester.suite('登录功能', [
  {
    name: '正确账号密码登录成功',
    steps: [
      { action: 'goto', url: '/login' },
      { action: 'fill', selector: '#email', value: 'user@example.com' },
      { action: 'fill', selector: '#password', value: 'password123' },
      { action: 'click', selector: 'button[type="submit"]' },
      { action: 'waitForSelector', selector: '.dashboard' },
      { action: 'assert', selector: '.dashboard', text: '欢迎回来' },
    ],
  },
  {
    name: '错误密码登录失败',
    steps: [
      { action: 'goto', url: '/login' },
      { action: 'fill', selector: '#email', value: 'user@example.com' },
      { action: 'fill', selector: '#password', value: 'wrongpassword' },
      { action: 'click', selector: 'button[type="submit"]' },
      { action: 'waitForSelector', selector: '.error-message' },
      { action: 'assert', selector: '.error-message', text: '密码错误' },
    ],
  },
])
```

### 3. 执行测试

```typescript
const results = await tester.run()

console.log(results.summary)
// {
//   total: 10,
//   passed: 8,
//   failed: 2,
//   skipped: 0,
//   duration: 45000,
// }
```

### 4. 生成报告

```typescript
const report = tester.generateReport({
  format: 'html',
  output: './test-results/report.html',
  includeScreenshots: true,
  includeLogs: true,
})
```

## 输入

| 参数 | 类型 | 必填 | 说明 |
|------|------|------|------|
| suite | string | 是 | 测试套件名称 |
| cases | TestCase[] | 是 | 测试用例列表 |
| options | object | 否 | 执行选项 |

### TestCase 结构

```typescript
interface TestCase {
  id?: string
  name: string
  steps: TestStep[]
  tags?: string[]
  priority?: 'critical' | 'high' | 'medium' | 'low'
}
```

### TestStep 结构

```typescript
interface TestStep {
  action: 'goto' | 'click' | 'fill' | 'select' | 'wait' | 'screenshot' | 'assert'
  selector?: string
  url?: string
  value?: string
  text?: string
  timeout?: number
}
```

## 输出

| 字段 | 类型 | 说明 |
|------|------|------|
| summary | Summary | 测试汇总 |
| results | TestResult[] | 每个测试用例的结果 |
| report | string | 报告文件路径 |

### Summary 结构

```typescript
interface Summary {
  total: number
  passed: number
  failed: number
  skipped: number
  duration: number        // 毫秒
  passRate: number        // 百分比
  timestamp: string
}
```

### TestResult 结构

```typescript
interface TestResult {
  id: string
  name: string
  status: 'passed' | 'failed' | 'skipped'
  duration: number
  steps: StepResult[]
  error?: {
    message: string
    screenshot?: string
    stack?: string
  }
  metadata: {
    browser: string
    viewport: string
    timestamp: string
  }
}
```

## 示例

### 端到端测试

```yaml
input:
  suite: 用户注册流程
  cases:
    - name: 完整注册流程
      priority: critical
      steps:
        - action: goto
          url: /register
        - action: fill
          selector: '#username'
          value: 'newuser123'
        - action: fill
          selector: '#email'
          value: 'newuser@example.com'
        - action: fill
          selector: '#password'
          value: 'SecurePass123!'
        - action: click
          selector: 'button[type="submit"]'
        - action: waitForSelector
          selector: '.success-message'
          timeout: 10000
output:
  summary:
    total: 1
    passed: 1
    failed: 0
    duration: 8500
  results:
    - status: passed
      duration: 8500
```

### 回归测试

```yaml
input:
  suite: 核心功能回归
  cases:
    - name: 登录
      tags: [smoke, auth]
      priority: critical
    - name: 注册
      tags: [smoke, auth]
      priority: critical
    - name: 商品搜索
      tags: [core, search]
      priority: high
    - name: 购物车
      tags: [core, commerce]
      priority: high
output:
  summary:
    total: 4
    passed: 4
    failed: 0
    passRate: 100
```

## 测试类型

### 1. 冒烟测试（Smoke Testing）

快速验证核心功能是否可用。

```typescript
tester.suite('Smoke Tests', smokeCases, {
  parallel: true,
  stopOnFirstFail: false,
})
```

### 2. 功能测试（Feature Testing）

验证新功能按预期工作。

```typescript
tester.suite('New Feature: Dark Mode', featureCases, {
  screenshotOnFail: true,
  videoRecording: true,
})
```

### 3. 回归测试（Regression Testing）

确保现有功能未被破坏。

```typescript
tester.suite('Regression Suite', regressionCases, {
  tags: ['regression'],
  parallel: 3,
})
```

### 4. 端到端测试（E2E Testing）

模拟真实用户操作流程。

```typescript
tester.suite('E2E: Checkout Flow', e2eCases, {
  browser: 'chromium',
  viewport: { width: 1920, height: 1080 },
  simulateMobile: false,
})
```

## 最佳实践

1. **使用 Page Object 模式**

   ```typescript
   class LoginPage {
     constructor(private page: Page) {}

     async login(email: string, password: string) {
       await this.page.fill('#email', email)
       await this.page.fill('#password', password)
       await this.page.click('button[type="submit"]')
     }
   }

   const loginPage = new LoginPage(page)
   await loginPage.login('user@example.com', 'password')
   ```

2. **数据驱动测试**

   ```typescript
   const testData = [
     { email: 'user1@example.com', password: 'pass1' },
     { email: 'user2@example.com', password: 'pass2' },
   ]

   for (const data of testData) {
     await tester.runCase({
       name: `Login with ${data.email}`,
       steps: [...],
       data,
     })
   }
   ```

3. **并行执行**

   ```typescript
   tester.run({
     parallel: 4,
     retries: 2,
     sequential: ['critical-flow'],  // 关键流程串行
   })
   ```

4. **失败自动截图**

   ```typescript
   tester.configure({
     screenshotOnFail: true,
     screenshotPath: './test-results/screenshots/',
     videoRecording: true,
     consoleLogs: true,
   })
   ```

## 集成

### CI/CD 集成

```yaml
# GitHub Actions
- name: Run QA Tests
  run: npm run test:qa
  env:
    BASE_URL: ${{ secrets.STAGING_URL }}
```

### 测试报告

```typescript
// 上传到测试管理平台
await tester.uploadReport({
  platform: 'qase',
  projectId: 'abc123',
  apiToken: process.env.QASE_TOKEN,
})
```

## 依赖

- Puppeteer 或 Playwright
- Node.js 18+

## 版本历史

- 1.0.0 (2026-04-20): 初始版本

---

**贡献者**：system
**许可证**：MIT
