---
name: devflow
description: "软件研发全流程助手。用于新建或迭代软件项目，以及需求澄清、PRD、架构、原型、前后端、数据建模、测试、部署和交付文档任务。先对齐需求再分阶段推进，不绑定技术栈；普通问答无需启动全流程。"
---

# Devflow · 软件研发全流程助手

> **本项目适配：** 本仓库的事实与约定以根目录 `AGENTS.md` 和 `.agents/rules/` 为准，本 skill 只提供方法；按任务范围取用所需阶段，不强制走完整流程或新建文档。仓库尚无 `docs/` 目录，未经用户要求不要新建文档或把产出写进仓库。验证命令见 `AGENTS.md`；未经用户明确要求不得提交或推送。

本包将已安装的 devflow 技能组合整理为单个可加载入口，保留 15 份原始说明。本文件为 2026-10-12 新增的整合入口；原始模块未改写，来源与许可见 SOURCE.md 和 LICENSE。

## 加载与执行
1. 首次使用先读取 [总控规则](references/devflow.md)，再按本次任务读取下表对应阶段；不要一次读完全部文件。
2. 相对路径均基于本技能所在目录解析。表中的阶段是包内参考材料，不要求宿主预先安装同名子技能。原文“调用某个 devflow 子 skill”指读取本包对应文件并执行其方法，不虚构工具调用。
3. 新建或迭代软件先按需求阶段澄清，形成书面结论并确认；已有确认材料先复用，只补充影响任务的缺口。只做指定阶段时先检查其必要输入，不擅自扩展为全项目重做。
4. 每阶段保存与任务规模相称的产出，按原流程确认并交接。技术版本、路径和业务约定写入项目事实文件；不编造信息、测试结果或部署状态。
5. 用户要求精简时合并文档和阶段汇报、只读必要参考；遵循用户明确的范围和已有授权。数据库设计可在编码之前完成，按真实依赖安排顺序。

## 阶段路由
| 阶段 | 读取材料 | 输出 |
|---|---|---|
| 0 需求澄清 | [devflow-requirements](references/devflow-requirements.md) | 需求结论纪要 |
| 1 需求文档 | [devflow-prd](references/devflow-prd.md) | PRD 与验收标准 |
| 2 产品定义 | [devflow-product-definition](references/devflow-product-definition.md) | 角色、权限及功能矩阵 |
| 3 架构设计 | [devflow-architecture](references/devflow-architecture.md) | 分层、目录及架构决策 |
| 4 原型设计 | [devflow-prototype](references/devflow-prototype.md) | 页面布局及交互流程 |
| 5 视觉设计 | [devflow-design-style](references/devflow-design-style.md) | 配色、字体及设计 Token |
| 6 技术选型 | [devflow-tech-stack](references/devflow-tech-stack.md) | 技术栈、版本及运行约定 |
| 7 代码规范 | [devflow-code-conventions](references/devflow-code-conventions.md) | 命名、校验及错误处理约束 |
| 8 前端开发 | [devflow-frontend-dev](references/devflow-frontend-dev.md) | 页面、组件及交互实现 |
| 9 后端开发 | [devflow-backend-dev](references/devflow-backend-dev.md) | API、鉴权及业务逻辑 |
| 10 数据库设计 | [devflow-database](references/devflow-database.md) | 数据模型及迁移方案 |
| 11 测试验证 | [devflow-testing](references/devflow-testing.md) | 测试策略、冒烟及测试报告 |
| 12 部署运维 | [devflow-deployment](references/devflow-deployment.md) | 部署、验证及回滚说明 |
| 13 交付文档 | [devflow-docs](references/devflow-docs.md) | 用户手册、开发及交接文档 |

## 宿主适配
原文提到的提问、文档生成和执行工具，使用当前平台实际具备的等价能力。没有提问工具时直接在对话中提问；没有 Word/PDF 工具时输出 Markdown 并说明限制。不要声称工具已存在、命令已执行或文件已生成。
文件编辑、代码运行、部署及外部变更以宿主能力和用户授权为边界；需求确认不等于获得部署凭据或生产环境操作权限。遇到缺少运行环境时提供可执行步骤，明确尚未验证部分。

详细用法与可复制提示词见 [使用指南](README.md)。
