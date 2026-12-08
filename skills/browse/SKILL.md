---
name: browse
description: 使用无头浏览器进行网页浏览和交互测试
tags: [browse, browser, testing, qa]
version: 1.0.0
author: system
created: 2026-04-20
---

# Browse Skill

## 简介

使用无头浏览器（Headless Browser）进行网页浏览、元素交互、表单填写和截图。

## 触发条件

当需要以下操作时使用此 Skill：
- 打开并浏览网页
- 与页面元素交互（点击、输入、选择）
- 填写表单
- 截取页面截图
- 提取页面数据
- 测试响应式布局

## 执行流程

### 1. 初始化浏览器

```typescript
import { launchBrowser } from '@/browse'

const browser = await launchBrowser({
  headless: true,
  viewport: { width: 1280, height: 720 }
})
```

### 2. 导航到页面

```typescript
const page = await browser.newPage()
await page.goto('https://example.com')
```

### 3. 交互操作

```typescript
// 点击元素
await page.click('#submit-button')

// 输入文本
await page.fill('input[name="email"]', 'user@example.com')

// 选择下拉框
await page.selectOption('select#country', 'US')

// 截图
await page.screenshot({ path: 'screenshot.png' })
```

### 4. 提取数据

```typescript
// 获取文本
const title = await page.textContent('h1')

// 获取属性
const link = await page.getAttribute('a', 'href')

// 获取多个元素
const items = await page.$$eval('li', els => els.map(el => el.textContent))
```

### 5. 关闭浏览器

```typescript
await browser.close()
```

## 输入

| 参数 | 类型 | 必填 | 说明 |
|------|------|------|------|
| url | string | 是 | 目标 URL |
| action | 'navigate' \| 'click' \| 'fill' \| 'screenshot' \| 'extract' | 是 | 操作类型 |
| selector | string | 部分 | CSS 选择器 |
| value | string | 部分 | 输入值 |
| options | object | 否 | 额外选项 |

## 输出

| 字段 | 类型 | 说明 |
|------|------|------|
| success | boolean | 操作是否成功 |
| data | any | 操作结果数据 |
| screenshot | string | 截图路径（可选） |
| error | string | 错误信息（可选） |

## 示例

### 浏览网页

```yaml
input:
  url: https://github.com
  action: navigate
output:
  success: true
  title: GitHub
```

### 截取截图

```yaml
input:
  url: https://example.com
  action: screenshot
  options:
    fullPage: true
output:
  success: true
  screenshot: /tmp/screenshot-001.png
```

### 提取页面数据

```yaml
input:
  url: https://news.ycombinator.com
  action: extract
  selector: '.titleline > a'
output:
  success: true
  data:
    - "Example Domain"
    - "HN: Anonymous"
    - "..."
```

## 最佳实践

1. **页面加载等待**
   ```typescript
   // 等待网络空闲
   await page.goto(url, { waitUntil: 'networkidle0' })

   // 等待特定元素
   await page.waitForSelector('#content')
   ```

2. **错误处理**
   ```typescript
   try {
     await page.goto(url)
   } catch (error) {
     if (error instanceof Error && error.message.includes('net::ERR')) {
       // 网络错误处理
     }
   }
   ```

3. **资源清理**
   ```typescript
   // 使用 try-finally 确保关闭
   const browser = await launchBrowser()
   try {
     // 操作
   } finally {
     await browser.close()
   }
   ```

4. **代理设置**
   ```typescript
   const browser = await launchBrowser({
     proxy: {
       server: 'http://proxy:8080',
       username: 'user',
       password: 'pass'
     }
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
