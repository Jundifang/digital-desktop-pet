# head
1. 模拟ctrl在程序外的影响


- 可交互
    - 对话框，聊天框✅
    - 语音输入✅
    - 接入大模型对话
        - 聊天历史记录
        - 思考过程显示✅
        - message 接口✅
    - tts模块✅
    - 实时聊天功能
- 工具性功能
    - 工具栏（翻译、分析）✅
    - 剪切板分析（可能）
    - 设置面板
    - 记忆功能


模型不同动作对应不同后续UI操作

- ✅窗口无法移动
- ✅模式状态遮挡模型

bug记录
- 聊天窗口多次打开位置会偏移
- 优化tts延迟














# Realtime Voice Agent(完整 Realtime Voice Agent 五层架构)

## Interrupt-Safe Memory & Context Synchronization Specification

This document defines how conversational memory MUST behave in a realtime,
interruptible voice interaction system.

Improper memory synchronization causes:

* context corruption
* hallucinated replies
* unfinished thoughts entering memory
* dialogue drift after interruption

This layer guarantees conversational consistency.

---

# 1. Core Principle

Realtime conversation produces **unstable intermediate data**.

Example:

User:

> 今天我想问你—

(interrupted)

LLM already started generating response.

⚠️ That response MUST NOT enter memory.

Only VERIFIED dialogue may persist.

---

# 2. Memory Layers

System memory MUST be separated.

```id="kn7hhk"
┌────────────────────┐
│ Long-Term Memory   │
├────────────────────┤
│ Stable Dialogue    │
├────────────────────┤
│ Working Memory     │
├────────────────────┤
│ Streaming Context  │
└────────────────────┘
```

---

# 3. Streaming Context (Volatile)

Contains:

```id="rqzhko"
partial transcript
current LLM tokens
unfinished sentences
```

Rules:

* NEVER persisted
* cleared on interruption
* exists only during turn

Lifetime:
milliseconds → seconds

---

# 4. Working Memory

Temporary confirmed exchange.

Example:

```id="b4rdx3"
User: 今天天气怎么样？
AI: 今天是晴天。
```

Stored AFTER successful completion.

Acts as short conversation buffer.

Size recommendation:

```id="l0n3wa"
last 6–10 turns
```

---

# 5. Stable Dialogue Memory

Promoted memory.

Only added when interaction satisfies:

```id="z1egc0"
turn completed
AND no interruption
AND response finished playback
```

Promotion event:

```id="a8y5j7"
DialogueCommitted
```

---

# 6. Long-Term Memory

Optional semantic storage.

Examples:

```id="a8kfrp"
user name
preferences
recurring topics
relationship tone
```

Written asynchronously.

Never blocks conversation.

---

# 7. Commit Protocol (CRITICAL)

Conversation follows transactional model.

---

## Step 1 — Begin Turn

```id="m5r3hw"
create TurnBuffer
```

Store:

* user transcript
* generated tokens

---

## Step 2 — Generation Phase

Tokens accumulate:

```id="x2uwik"
TurnBuffer.response += token
```

Memory NOT updated.

---

## Step 3 — Playback Verification

During Speaking state:

System monitors:

```id="k25rcl"
audio_finished == true
interrupt_flag == false
```

---

## Step 4 — Commit

ONLY THEN:

```id="fp7v8l"
WorkingMemory.push(turn)
```

---

## Step 5 — Promotion

Background task evaluates importance.

May promote to Stable Memory.

---

# 8. Interrupt Rollback

If interruption occurs ANYTIME:

```id="4i9lgv"
discard TurnBuffer
cancel commit
clear streaming context
```

Conversation history remains clean.

---

# 9. Memory Consistency Rule

AI must never remember words it never finished saying.

Forbidden scenario:

```id="8hzckn"
AI starts sentence →
user interrupts →
sentence saved anyway
```

This produces logical drift.

---

# 10. Context Reconstruction

Each new LLM request builds context:

```id="cxt5rv"
System Prompt
+ Stable Dialogue
+ Working Memory
+ Latest User Turn
```

Streaming data excluded.

---

# 11. Async Memory Writer

Memory operations MUST run separately.

```id="l2fgqq"
tokio::spawn(memory_writer)
```

Never delay response pipeline.

---

# 12. Memory Conflict Prevention

Before commit:

Verify state:

```id="y6h6r5"
state == Idle
OR Listening
```

If still Speaking → delay commit.

---

# 13. Recovery After Crash

On restart:

Restore ONLY:

```id="fsc83k"
Stable Dialogue
Long-Term Memory
```

Discard unfinished turns.

---

# 14. Multi-Character Isolation

Each character owns memory namespace.

```id="8m3c9k"
memory/
 ├─ maid/
 ├─ catgirl/
 └─ narrator/
```

Prevents personality leakage.

---

# 15. Latency Requirement

Memory system MUST add:

```id="3xikjr"
0ms blocking latency
```

All writes async.

---

# 16. Canonical Turn Lifecycle

```id="2fw4ru"
Listening
 ↓
Thinking
 ↓
Speaking
 ↓
Playback Finished
 ↓
Commit Memory
 ↓
Idle
```

Interrupt anywhere → rollback.

---

# 17. Behavioral Goal

User perception:

```id="xaqh0n"
AI remembers correctly,
even during rapid interruptions.
```

Conversation feels continuous and coherent.

---

# END MEMORY SPEC
