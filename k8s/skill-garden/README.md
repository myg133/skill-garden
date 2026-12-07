# skill-garden 命名空间的实际部署清单

> 这套清单描述的是**集群里 `skill-garden` 命名空间的真实形态**（2026-12 核对），
> 与上级目录 `k8s/*.yaml` 那套 `aionhive` 通用示例不是一回事；以本目录为准。

## 架构

```
Ingress skill-garden.local.anspire.cn (traefik, :80)
  ├─ /api /mcp /sse /health ─→ Service api:80 ─→ Pod api:8080
  └─ /                       ─→ Service api:80 ─→ 同一 Pod（自带 Admin SPA）
```

- **单镜像**：`aigccontainer.azurecr.cn/skill-garden-api:<tag>`
  同时提供 API 与 Admin 静态资源（`SKILLGARDEN_ADMIN_DIST=/app/admin/dist`）。
  v0.3.0 之前的 `web`（nginx 静态）部署已下线，避免「旧前端 + 新后端」错位。
- **数据库**：命名空间内 `db` StatefulSet（postgres:15-alpine）+ `pgdata-db-0` PVC。
  连接串由 Deployment 用 `DATABASE_HOST/PORT/NAME/USER` + `skill-garden-db.password` 组合。
- **持久化**：`skill-garden-data-pvc` 挂到 `/data`（技能文件、搜索索引、插件包）。
- **权限**：`runAsUser/fsGroup 1000`，与既有 PVC 属主一致；镜像内二进制 755，普通用户可执行。

## 与旧部署的差异（v0.3.0 升级）

| 项 | 旧 | 新 |
|---|---|---|
| 环境变量前缀 | `AION_HIVE_*` | `SKILLGARDEN_*`（旧名被静默忽略，必须改） |
| 前端 | 独立 `web` Deployment + nginx | 由 api 进程托管 |
| JWT 密钥位置 | ConfigMap 明文 | Secret `skill-garden-app` |
| 迁移 | 停在 040 | 启动时自动应用到 056 |

## 发布

```bash
# 1. 镜像已推送到 ACR 后，改 deployment-api.yaml 里的 image tag
# 2. 创建/更新应用 Secret（jwt 值必须与旧值一致，否则所有 token 失效）
kubectl -n skill-garden create secret generic skill-garden-app \
  --from-literal=jwt-secret="<existing jwt secret>" \
  --dry-run=client -o yaml | kubectl apply -f -

# 3. 配置与工作负载（ConfigMap 先落地，旧 Pod 不受影响；Deployment 触发重建）
kubectl apply -f configmap-api.yaml
kubectl apply -f deployment-api.yaml
kubectl -n skill-garden rollout status deploy/api --timeout=180s

# 4. 确认健康后切流量
kubectl apply -f ingress.yaml
kubectl -n skill-garden scale deploy/web --replicas=0

# 5. 验收
kubectl -n skill-garden logs deploy/api --tail=50 | grep -E 'Migration|Serving admin SPA|Starting HTTP'
curl -s -H 'Host: skill-garden.local.anspire.cn' http://<traefik-ip>/health
```

## 回滚

```bash
kubectl -n skill-garden rollout undo deploy/api
kubectl apply -f ../k8s-backup/ingress-skill-garden.yaml   # 或 git 回退本目录 ingess
kubectl -n skill-garden scale deploy/web --replicas=1
```

> 回滚必须**同步**回退 ConfigMap：新 ConfigMap 里没有 `AION_HIVE_*`，
> 旧镜像读不到会用默认值（JWT 密钥退回内置默认，等于全部 token 失效）。

## 注意

- **迁移没有分布式锁**：进程启动即执行迁移。`replicas > 1` 时多副本并发迁移会互相冲突，
  因此 Deployment 使用 `strategy: Recreate`、单副本。
- **`API_KEY_SALT` 不要补**：历史部署未设置该变量，存量 API Key 是用内置默认盐算的，
  补上会让所有 Key 立即失效。
- **插件沙箱不可用**：容器内没有 Docker 端点，`SKILLGARDEN_PLUGIN_RUNTIME_IMAGE`
  未配置时服务会拒绝执行插件代码（设计如此，不是故障）。
- 升级前请先备份：`kubectl -n skill-garden exec sts/db -- pg_dump -U postgres -d aiohive`。
