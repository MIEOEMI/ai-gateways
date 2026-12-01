# 把网关往纯 Rust 搬（rust-anything）

工具：[rust-anything](https://github.com/erkamyaman/rust-anything) —— 录下原实现的行为，Rust 端逐单元对齐，`app replay` 必须 100% 通过才允许切换。

## 已完成的准备（workbuddy / trae 各一份工作副本）

| 步骤 | workbuddy | trae |
|---|---|---|
| `analyze --whole-app` | 13 文件 / 9324 行 → 12 单元（7 可移植 / 4 谨慎 / 1 阻塞）| 18 文件 / 22930 行 → 18 单元（6 / 9 / 3）|
| `app record --http` | 25 个 HTTP 用例 | 36 个 HTTP 用例 |
| `app front-door` | Rust 入口（axum），25/25 通过，fallback 100% | 36/36 通过，fallback 100% |

front-door 是迁移的骨架：每个请求先过 Rust，没搬完的路由回落到原 Python 实现；
`app wire` 每搬一个路由，fallback 率就下降一档。

## 第一个搬完的单元：`deepseek_thinking.py`

（DeepSeek thinking 注入 + 多轮 `reasoning_content` 回填，原 106 行 / 4 个函数）

```bash
rust-anything bridge   . deepseek_thinking.py      # 生成 rust/deepseek-thinking-rs（PyO3）
# 在 src/port.rs 里逐个实现
rust-anything record   rust/deepseek-thinking-rs   # 612 个用例
rust-anything build    rust/deepseek-thinking-rs
rust-anything diff     rust/deepseek-thinking-rs   # 612/612 一致
rust-anything gate     rust/deepseek-thinking-rs   # fmt / clippy / test / 行为 / 反作弊 全过
rust-anything enable   rust/deepseek-thinking-rs   # Python 调用点切到 Rust（可一键 disable）
rust-anything app replay .                         # 仍是 25/25
```

切换后带杀开关：`RUST_ANYTHING_UNIT_DEEPSEEK_THINKING=original` 走回原实现。

## 注意

- 这个 crate 录制的用例要求上游 `deepseek_thinking.py` 在同目录可导入；`record`/`diff` 在工作副本里跑。
- gate 会拒绝把录制值写进代码（`literals` 检查）、拒绝 `unwrap`、要求 clippy 零警告。
- 生成的 `pyconv.rs` 在新 rustc 上会触发 `chunks_exact` 常量大小的 lint，改为 `as_chunks::<2>()` 才能过 gate。
- PyO3 扩展是按录制时用的解释器编译的；部署到网关自己的 venv 时要按那个 Python 重新 `rust-anything build`。
