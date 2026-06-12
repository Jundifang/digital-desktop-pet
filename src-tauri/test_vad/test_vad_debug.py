#!/usr/bin/env python3
import os
import sys
import numpy as np
import wave

print("=== Silero VAD 调试程序 ===\n")

# 获取脚本所在目录
script_dir = os.path.dirname(os.path.abspath(__file__))
project_root = os.path.abspath(os.path.join(script_dir, "../.."))

wav_path = os.path.join(project_root, "tools/whisper/test/test.wav")
model_path = os.path.join(project_root, "models/silero_vad.onnx")

print(f"项目根目录: {project_root}")
print(f"脚本目录: {script_dir}")

print(f"\n1. 检查 WAV 文件: {wav_path}")
if os.path.exists(wav_path):
    size_kb = os.path.getsize(wav_path) / 1024
    print(f"   ✅ WAV 文件存在 (大小: {size_kb:.0f} KB)")
else:
    print("   ❌ WAV 文件不存在")
    sys.exit(1)

print(f"\n2. 检查模型文件: {model_path}")
if os.path.exists(model_path):
    size_kb = os.path.getsize(model_path) / 1024
    print(f"   ✅ 模型文件存在 (大小: {size_kb:.0f} KB)")
else:
    print("   ❌ 模型文件不存在")
    sys.exit(1)

print("\n3. 加载 ONNX Runtime...")
try:
    import onnxruntime as ort
    print("   ✅ ONNX Runtime 加载成功")
    print(f"   版本: {ort.__version__}")
except ImportError:
    print("   ❌ ONNX Runtime 加载失败")
    sys.exit(1)

print("\n4. 加载 VAD 模型并检查输入输出...")
session = ort.InferenceSession(model_path, providers=['CPUExecutionProvider'])
print("   ✅ VAD 模型加载成功")

print("\n   模型输入:")
for i, input in enumerate(session.get_inputs()):
    print(f"   {i+1}. {input.name}: {input.shape}")

print("\n   模型输出:")
for i, output in enumerate(session.get_outputs()):
    print(f"   {i+1}. {output.name}: {output.shape}")

print("\n5. 读取 WAV 文件...")
try:
    with wave.open(wav_path, 'rb') as wav_file:
        n_channels = wav_file.getnchannels()
        sample_width = wav_file.getsampwidth()
        framerate = wav_file.getframerate()
        n_frames = wav_file.getnframes()
        duration = n_frames / framerate
        
        print(f"   声道数: {n_channels}")
        print(f"   采样宽度: {sample_width} bytes")
        print(f"   采样率: {framerate} Hz")
        print(f"   总帧数: {n_frames}")
        print(f"   时长: {duration:.2f} 秒")
        
        # 读取音频数据
        raw_data = wav_file.readframes(n_frames)
        
        # 转换为 numpy 数组
        if sample_width == 2:
            audio_data = np.frombuffer(raw_data, dtype=np.int16)
        elif sample_width == 4:
            audio_data = np.frombuffer(raw_data, dtype=np.int32)
        else:
            print(f"   ❌ 不支持的采样宽度: {sample_width}")
            sys.exit(1)
        
        # 转换为 float32 并归一化到 [-1, 1]
        audio_data = audio_data.astype(np.float32) / np.iinfo(np.int16).max
        
        # 如果是立体声，转换为单声道
        if n_channels == 2:
            audio_data = audio_data.reshape(-1, 2).mean(axis=1)
            print("   已转换为单声道")
        
        print(f"   样本数: {len(audio_data)}")
        
except Exception as e:
    print(f"   ❌ 读取 WAV 文件失败: {e}")
    sys.exit(1)

print("\n6. 重采样到 16kHz...")
if framerate != 16000:
    # 简单的线性重采样
    ratio = 16000 / framerate
    new_length = int(len(audio_data) * ratio)
    indices = np.linspace(0, len(audio_data) - 1, new_length)
    audio_data = np.interp(indices, np.arange(len(audio_data)), audio_data)
    print(f"   已重采样到 16kHz，新样本数: {len(audio_data)}")
else:
    print("   已经是 16kHz，无需重采样")

print("\n7. 检查音频数据...")
print(f"   音频数据类型: {audio_data.dtype}")
print(f"   音频数据范围: [{audio_data.min():.4f}, {audio_data.max():.4f}]")
print(f"   音频数据均值: {audio_data.mean():.4f}")
print(f"   音频数据标准差: {audio_data.std():.4f}")

# 检查是否有明显的音频信号
rms = np.sqrt(np.mean(audio_data**2))
print(f"   音频 RMS: {rms:.4f}")
if rms < 0.01:
    print("   ⚠️  音频信号非常弱，可能是静音")
else:
    print("   ✅ 检测到明显的音频信号")

print("\n8. 测试不同的 VAD 输入格式...")

# 测试 1: 原始格式（我们当前的实现）
print("\n   测试 1: 原始格式 (512 samples)")
frame_size = 512
hop_size = 256

# 初始化状态（我们的实现使用的维度）
h = np.zeros((2, 1, 64), dtype=np.float32)
c = np.zeros((2, 1, 64), dtype=np.float32)
sr = np.array([16000], dtype=np.int64)

speech_probs1 = []

for i in range(0, len(audio_data) - frame_size + 1, hop_size):
    frame = audio_data[i:i + frame_size]
    if len(frame) < frame_size:
        frame = np.pad(frame, (0, frame_size - len(frame)), mode='constant')
    
    input_frame = frame.reshape(1, -1).astype(np.float32)
    
    try:
        inputs = {
            'input': input_frame,
            'sr': sr,
            'h': h,
            'c': c
        }
        
        outputs = session.run(None, inputs)
        prob = outputs[0][0][0]
        speech_probs1.append(prob)
        
        # 更新状态
        h = outputs[1]
        c = outputs[2]
        
    except Exception as e:
        print(f"   ❌ 测试 1 失败: {e}")
        break

if speech_probs1:
    print(f"   处理帧数: {len(speech_probs1)}")
    print(f"   最大语音概率: {max(speech_probs1):.4f}")
    print(f"   最小语音概率: {min(speech_probs1):.4f}")
    print(f"   平均语音概率: {sum(speech_probs1)/len(speech_probs1):.4f}")

# 测试 2: 官方格式（使用 state 输入）
print("\n   测试 2: 官方格式 (使用 state 输入)")

# 初始化状态（官方使用的维度）
state = np.zeros((2, 1, 128), dtype=np.float32)
sr = np.array([16000], dtype=np.int64)

# 上下文缓冲区（官方使用）
context_size = 64
context = np.zeros(context_size, dtype=np.float32)

speech_probs2 = []

for i in range(0, len(audio_data) - frame_size + 1, hop_size):
    frame = audio_data[i:i + frame_size]
    if len(frame) < frame_size:
        frame = np.pad(frame, (0, frame_size - len(frame)), mode='constant')
    
    # 拼接上下文
    input_with_context = np.concatenate([context, frame])
    input_frame = input_with_context.reshape(1, -1).astype(np.float32)
    
    try:
        inputs = {
            'input': input_frame,
            'state': state,
            'sr': sr
        }
        
        outputs = session.run(None, inputs)
        prob = outputs[0][0][0]
        speech_probs2.append(prob)
        
        # 更新状态和上下文
        state = outputs[1]
        if len(frame) >= context_size:
            context = frame[-context_size:]
        
    except Exception as e:
        print(f"   ❌ 测试 2 失败: {e}")
        break

if speech_probs2:
    print(f"   处理帧数: {len(speech_probs2)}")
    print(f"   最大语音概率: {max(speech_probs2):.4f}")
    print(f"   最小语音概率: {min(speech_probs2):.4f}")
    print(f"   平均语音概率: {sum(speech_probs2)/len(speech_probs2):.4f}")

print("\n9. 结果分析...")
if speech_probs1 and speech_probs2:
    print("   测试 1 (我们的实现) 平均概率: {:.4f}".format(sum(speech_probs1)/len(speech_probs1)))
    print("   测试 2 (官方格式) 平均概率: {:.4f}".format(sum(speech_probs2)/len(speech_probs2)))
    
    if max(speech_probs2) > max(speech_probs1):
        print("   ✅ 官方格式检测到更高的语音概率")
    else:
        print("   ⚠️  两种格式效果相似")

print("\n10. 检查模型输入输出名称...")
print("   输入名称:")
for input in session.get_inputs():
    print(f"     - {input.name}")
print("   输出名称:")
for output in session.get_outputs():
    print(f"     - {output.name}")

print("\n✅ 调试完成！")
