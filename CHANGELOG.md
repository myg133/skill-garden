# Changelog

所有重要的项目变更都将记录在此文件中。

## [Unreleased]

### 新增功能

#### REQ-003 Phase 2 Stage 3: SaaS 自助申请 + 审批流程

- **申请创建租户 API**: 当 `TENANT_MODE=saas` 且 `SELF_SERVICE_TENANT=true` 且 `TENANT_APPROVAL_REQUIRED=true` 时启用
- **申请接口**: `POST /admin/tenants/requests` - 用户提交创建租户申请
- **申请列表**: `GET /admin/tenants/requests` - super_admin 查看所有申请
- **审批接口**: `PUT /admin/tenants/requests/:id` - 审批（approve/reject）
- **自动创建**: 审批通过时自动创建租户并分配 tenant_admin 角色
- **配额检查**: 支持 `MAX_TENANTS_PER_USER` 限制
- **前端申请表单**: SaaS 模式下显示"申请创建租户"按钮和表单
- **前端审批列表**: super_admin 可查看和审批所有申请

### 数据库改动

- 新增 `tenant_creation_requests` 表 - 存储租户创建申请记录

### 后端改动

- `src/models/tenant.rs`: 新增 `TenantCreationRequest`、`RequestStatus` 模型
- `src/db/repositories/tenant.rs`: 新增请求仓储方法
- `src/services/admin/tenant.rs`: 新增请求业务逻辑
- `src/api/models.rs`: 新增 API 请求/响应模型
- `src/api/handlers/tenants.rs`: 新增申请/审批 API handler
- `src/api/routes.rs`: 注册新路由

### 前端改动

- `admin/src/lib/api.js`: 新增申请 API 方法
- `admin/src/routes/Tenants.svelte`: 申请按钮、表单、审批列表
- `admin/src/i18n/zh.json` & `admin/src/i18n/en.json`: 新增国际化文本

---

#### REQ-003 Phase 2 Stage 2: 企业模式手动创建租户 + 指定管理员

- **企业模式租户创建**: `private_enterprise` / `internal_delivery` 模式下创建租户必须指定首个管理员
- **admin_email 必填**: 企业模式下 `POST /admin/tenants` 请求体必须包含 `admin_email`
- **自动分配 tenant_admin**: 创建租户时自动将被指定用户设为该租户的 tenant_admin
- **用户验证**: 如果指定的 admin_email 用户不存在，返回友好错误信息
- **租户详情管理员管理**: 在租户详情页可查看、添加、移除租户管理员

### 前端改动

- **Tenants.svelte**: 创建租户弹窗增加管理员邮箱字段和用户搜索功能
- **TenantDetail.svelte**: 租户详情页增加管理员管理功能（添加/移除管理员）

### 后端改动

- **src/api/models.rs**: `CreateTenantBody` 新增 `admin_email` 字段
- **src/api/handlers/tenants.rs**: 创建租户逻辑支持企业模式，自动创建 tenant_role_assignment

---

#### REQ-003 Phase 2 Stage 1: SaaS 自动创建租户

- **运营模式开关**: 通过环境变量 `SKILLGARDEN_TENANT_MODE` 配置平台运营模式
  - `saas`: SaaS 多租户模式
  - `private_enterprise`: 企业私有化部署
  - `internal_delivery`: 内部交付
- **注册时自动创建租户**: SaaS 模式下用户注册时填写租户名称，自动创建租户
- **自动分配 tenant_admin**: 注册用户自动成为该租户的 tenant_admin
- **SaaS 模式配置选项**:
  - `SKILLGARDEN_SELF_SERVICE_TENANT`: 是否允许用户自助创建租户
  - `SKILLGARDEN_MAX_TENANTS_PER_USER`: 每用户允许创建的租户数量上限
  - `SKILLGARDEN_TENANT_APPROVAL_REQUIRED`: 是否需要审批

### 改动文件

- `src/lib.rs`: 新增 `TenantMode` 枚举和 `TenantConfig` 配置结构
- `src/api/models.rs`: `UserRegisterBody` 新增 `tenant_name` 字段
- `src/api/handlers/users.rs`: 注册逻辑扩展，自动创建租户
- `src/api/http_state.rs`: 状态中添加 `tenant_config`
- `src/utils/mod.rs`: 新增 `slugify` 工具函数
- `admin/src/routes/Register.svelte`: 注册表单增加租户名称字段
- `admin/src/lib/api.js`: `userRegister` 支持 `tenant_name` 参数
- `.env.example`: 新增配置项文档

---

## [0.3.0] - 2026-04-20

### 重大更新

#### 技术栈确认

- **后端**: Rust + Axum
- **前端**: Svelte (MVP 4)
- **协议**: MCP (官方 Rust crate, SSE + streamable-http)
- **搜索**: Tantivy + tantivy-tokenizer (jieba 分词)
- **文件锁**: fs2

#### 工程架构评审完成

通过 plan-eng-review 的完整评审，确认以下架构决策：

| 决策 | 方案 |
|------|------|
| 并发写入 | fs2 文件锁 |
| 全文搜索 | Tantivy 嵌入式索引 |
| 错误处理 | 统一 Response + ErrorCode |
| 数据验证 | Rust 结构体验证 + 安全扫描 |
| SKILL.md 格式 | 添加 updated, compatibility, dependencies 字段 |
| 目录结构 | src/ + data/ + skills/ 分离 |
| 索引同步 | 新建/更新时增量 |
| Skill 冲突 | 同一 Agent 可覆盖自己的 |
| 评价真实性 | 置信度权重机制 |
| 版本升级 | 智能提示 |
| 安全检查 | 大小限制 + 恶意内容检测 |
| 竞态条件 | 文件锁保护 |
| 索引一致性 | 两阶段提交 + 启动自愈 |

#### 目录结构标准化

```
src/
├── main.rs
├── lib.rs
├── mcp/          # MCP 协议实现
├── services/     # 业务逻辑
├── models/       # 数据模型
├── schemas/      # 验证
└── utils/        # 工具类
```

#### 核心机制实现

- **置信度权重**: 基于历史一致性、最近时间、多数一致性等因素
- **限流机制**: 每个 Agent 对同一 Skill 每天最多 10 条评价
- **安全验证**: 1MB 大小限制、恶意内容检测

### 文档更新

- `docs/ARCHITECTURE.md` - 完整技术架构 + 数据流 + 存储设计
- `docs/MVP.md` - 详细任务列表 + Rust 技术栈

### 新增验证指标

- 评价数据质量：置信度 > 0.7

---

## [0.2.0] - 2026-04-20

### 重大更新

#### 设计重构

- **核心叙事更新**：从"新 Agent 继承老 Agent 能力"改为"Agent 网络共享各自的能力和经验"
- **定位明确**：配套 ClawPool（数字员工集群）销售
- **上下文清晰**：针对跨容器/跨服务器/跨云的真正隔离环境

#### Skills 评价设计

- **结构化评价**：从文本评价改为量化指标评价
- **评价对象明确**：评价给 Agent 看，不是给人看
- **新评价参数**：success, duration_ms, error_type, tags

#### MVP 分阶段

- **MVP 1-3**：Agent 侧核心（不含管理平台）
- **MVP 4**：管理平台（后续迭代）
- **验收标准细化**：Skills 复用率 > 30%

### 文档更新

- `docs/DESIGN.md` - 完全重写，反映新理解
- `docs/MVP.md` - MVP 阶段重新划分
- `docs/ARCHITECTURE.md` - 技术架构细化
- `setup/setup.md` - Agent 工作流更新
- `CLAUDE.md` - 上下文更新
- `README.md` - 重新组织

### 术语更新

| 旧术语 | 新术语 | 说明 |
|--------|--------|------|
| 协作 | 共享 | 更准确描述跨隔离环境的 Skills 传递 |
| 文本评价 | 结构化评价 | Agent 可直接使用的量化指标 |

---

## [0.1.0] - 2026-04-20

### 初始版本

- 项目初始化
- 设计文档创建
- MVP 规划
- 基础 Skills 模板（browse, review, qa）
- setup.md 初稿

### 创建的文件

```
docs/
├── DESIGN.md
├── ARCHITECTURE.md
└── MVP.md

skills/
├── _templates/skill-template/
├── browse/
├── review/
└── qa/

setup/
└── setup.md
```
