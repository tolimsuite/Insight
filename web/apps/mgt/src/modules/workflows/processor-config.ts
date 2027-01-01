import type { ProcessorKindDto } from '@insight/api-client';

import { isJsonObject } from '@/utils/json';
import type { JsonBuildResult } from '@/utils/json';

export type ProcessorKind = ProcessorKindDto;

export interface ProcessorConfigFormValues {
  video_codec?: string;
  audio_codec?: string;
  format?: string;
  crf?: number | null;
  preset?: string;
  hwaccel?: string;
  video_bitrate?: string;
  audio_bitrate?: string;
  remove_input_on_success?: boolean;
  output_path?: string;
  faststart?: boolean;
  overwrite?: boolean;
  passthrough_non_video?: boolean;
  timestamp_secs?: number | null;
  width?: number | null;
  height?: number | null;
  quality?: number | null;
  preserve_resolution?: boolean;
  filename_suffix?: string;
  bitrate?: string;
  sample_rate?: number | null;
  channels?: number | null;
  compression_level?: number | null;
  title?: string;
  artist?: string;
  date?: string;
  album?: string;
  comment?: string;
  font_name?: string;
  font_size?: number | null;
  opacity?: number | null;
  resolution_mode?: string;
  fonts_dir?: string;
  operation?: string;
  destination?: string;
  content?: string;
  max_retries?: number | null;
  execute_mode?: 'shell' | 'program';
  command?: string;
  program?: string;
  args?: string[];
}

export const VIDEO_CODEC_OPTIONS = [
  { label: '复制（不转码）', value: 'copy' },
  { label: 'H.264', value: 'h264' },
  { label: 'H.265', value: 'h265' },
  { label: 'VP9', value: 'vp9' },
  { label: 'AV1', value: 'av1' },
  { label: 'SVT-AV1', value: 'libsvtav1' },
  { label: 'H.264 NVENC', value: 'h264nvenc' },
  { label: 'HEVC NVENC', value: 'hevcnvenc' },
  { label: 'AV1 NVENC', value: 'av1nvenc' },
  { label: 'H.264 QSV', value: 'h264_qsv' },
  { label: 'HEVC QSV', value: 'hevc_qsv' },
  { label: 'AV1 QSV', value: 'av1_qsv' },
  { label: 'VP9 QSV', value: 'vp9_qsv' },
  { label: 'H.264 VAAPI', value: 'h264_vaapi' },
  { label: 'HEVC VAAPI', value: 'hevc_vaapi' },
  { label: 'AV1 VAAPI', value: 'av1_vaapi' },
  { label: 'VP9 VAAPI', value: 'vp9_vaapi' },
  { label: 'H.264 VideoToolbox', value: 'h264_videotoolbox' },
  { label: 'HEVC VideoToolbox', value: 'hevc_videotoolbox' },
  { label: 'H.264 AMF', value: 'h264_amf' },
  { label: 'HEVC AMF', value: 'hevc_amf' },
  { label: 'AV1 AMF', value: 'av1_amf' },
  { label: 'H.264 Vulkan', value: 'h264_vulkan' },
  { label: 'HEVC Vulkan', value: 'hevc_vulkan' },
  { label: 'AV1 Vulkan', value: 'av1_vulkan' }
];

export const AUDIO_CODEC_OPTIONS = [
  { label: '复制（不转码）', value: 'copy' },
  { label: 'AAC', value: 'aac' },
  { label: 'MP3', value: 'mp3' },
  { label: 'Opus', value: 'opus' },
  { label: 'FLAC', value: 'flac' },
  { label: '禁用音频', value: 'none' }
];

export const PRESET_OPTIONS = [
  'ultrafast',
  'superfast',
  'veryfast',
  'faster',
  'fast',
  'medium',
  'slow',
  'slower',
  'veryslow',
  'p1',
  'p2',
  'p3',
  'p4',
  'p5',
  'p6',
  'p7',
  'll',
  'hq',
  'hp',
  'bd',
  'llhq',
  'llhp',
  'lossless',
  'losslesshp',
  'speed',
  'balanced',
  'quality',
  'high_quality'
].map((value) => ({ label: value, value }));

export const HWACCEL_OPTIONS = [
  { label: 'CPU（软件）', value: 'cpu' },
  { label: 'NVENC / CUDA', value: 'nvenc' },
  { label: 'QSV', value: 'qsv' },
  { label: 'VAAPI', value: 'vaapi' },
  { label: 'VideoToolbox', value: 'videotoolbox' },
  { label: 'AMF', value: 'amf' },
  { label: 'Vulkan', value: 'vulkan' }
];

export const AUDIO_FORMAT_OPTIONS = [
  { label: 'MP3', value: 'mp3' },
  { label: 'AAC', value: 'aac' },
  { label: 'FLAC', value: 'flac' },
  { label: 'Opus', value: 'opus' }
];

export const ARCHIVE_FORMAT_OPTIONS = [
  { label: 'ZIP', value: 'zip' },
  { label: 'tar.gz', value: 'targz' }
];

export const COPY_MOVE_OPERATION_OPTIONS = [
  { label: '复制', value: 'copy' },
  { label: '移动', value: 'move' }
];

export const DANMAKU_RESOLUTION_MODE_OPTIONS = [
  { label: '匹配画面比例', value: 'match_aspect' },
  { label: '匹配视频分辨率', value: 'match_video' },
  { label: '固定宽高', value: 'fixed' }
];

export const EXECUTE_MODE_OPTIONS = [
  { label: 'Shell 命令', value: 'shell' },
  { label: '可执行程序 + 参数', value: 'program' }
];

const EXPOSED_KEYS: Record<ProcessorKind, string[]> = {
  remux: [
    'video_codec',
    'audio_codec',
    'format',
    'crf',
    'preset',
    'hwaccel',
    'video_bitrate',
    'audio_bitrate',
    'remove_input_on_success'
  ],
  merge: [
    'format',
    'output_path',
    'faststart',
    'overwrite',
    'remove_input_on_success',
    'passthrough_non_video'
  ],
  thumbnail: [
    'timestamp_secs',
    'width',
    'quality',
    'preserve_resolution',
    'filename_suffix',
    'overwrite'
  ],
  audio_extract: ['format', 'bitrate', 'sample_rate', 'channels'],
  archive: ['format', 'compression_level'],
  metadata: ['artist', 'title', 'date', 'album', 'comment'],
  danmaku_to_ass: ['resolution_mode', 'width', 'height', 'font_name', 'font_size', 'opacity'],
  ass_burnin: ['video_codec', 'crf', 'preset', 'hwaccel', 'fonts_dir'],
  copy_move: ['operation', 'destination', 'overwrite'],
  strm: ['destination', 'content'],
  delete: ['max_retries'],
  execute: ['command', 'program', 'args']
};

function readString(raw: Record<string, unknown>, key: string): string | undefined {
  return typeof raw[key] === 'string' ? (raw[key] as string) : undefined;
}

function readNumber(raw: Record<string, unknown>, key: string): number | undefined {
  const value = raw[key];
  return typeof value === 'number' && Number.isFinite(value) ? value : undefined;
}

function readBoolean(raw: Record<string, unknown>, key: string): boolean | undefined {
  return typeof raw[key] === 'boolean' ? (raw[key] as boolean) : undefined;
}

function readStringArray(raw: Record<string, unknown>, key: string): string[] | undefined {
  const value = raw[key];
  if (!Array.isArray(value)) {
    return undefined;
  }
  return value.filter((item): item is string => typeof item === 'string');
}

function pickUnknownKeys(
  source: Record<string, unknown>,
  known: string[]
): Record<string, unknown> | undefined {
  const extra: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(source)) {
    if (!known.includes(key)) {
      extra[key] = value;
    }
  }
  return Object.keys(extra).length > 0 ? extra : undefined;
}

export function defaultProcessorConfig(processor: ProcessorKind): ProcessorConfigFormValues {
  switch (processor) {
    case 'remux':
      return {
        video_codec: 'copy',
        audio_codec: 'copy',
        hwaccel: 'cpu',
        remove_input_on_success: false
      };
    case 'merge':
      return {
        faststart: true,
        overwrite: true,
        remove_input_on_success: false,
        passthrough_non_video: true
      };
    case 'thumbnail':
      return {
        timestamp_secs: 10,
        width: 320,
        quality: 2,
        preserve_resolution: false,
        overwrite: true
      };
    case 'audio_extract':
      return {};
    case 'archive':
      return { format: 'zip', compression_level: 6 };
    case 'metadata':
      return {};
    case 'danmaku_to_ass':
      return {};
    case 'ass_burnin':
      return {
        video_codec: 'h264',
        crf: 23,
        preset: 'veryfast',
        hwaccel: 'cpu'
      };
    case 'copy_move':
      return { operation: 'copy', overwrite: false };
    case 'strm':
      return {};
    case 'delete':
      return { max_retries: 3 };
    case 'execute':
      return { execute_mode: 'shell', command: '', args: [] };
  }
}

export function processorConfigToForm(
  processor: ProcessorKind,
  rawConfig: unknown
): {
  config: ProcessorConfigFormValues;
  preservedConfig?: Record<string, unknown>;
} {
  const defaults = defaultProcessorConfig(processor);
  if (processor === 'execute') {
    if (typeof rawConfig === 'string') {
      return {
        config: { ...defaults, execute_mode: 'shell', command: rawConfig, args: [] }
      };
    }
    if (!isJsonObject(rawConfig)) {
      return { config: defaults };
    }
    const command = readString(rawConfig, 'command');
    const program = readString(rawConfig, 'program');
    const mode: 'shell' | 'program' = command || !program ? 'shell' : 'program';
    return {
      config: {
        ...defaults,
        execute_mode: mode,
        command: command ?? '',
        program: program ?? '',
        args: readStringArray(rawConfig, 'args') ?? []
      },
      preservedConfig: pickUnknownKeys(rawConfig, EXPOSED_KEYS.execute)
    };
  }
  if (!isJsonObject(rawConfig)) {
    return { config: defaults };
  }
  const raw = rawConfig;
  const preservedConfig = pickUnknownKeys(raw, EXPOSED_KEYS[processor]);
  switch (processor) {
    case 'remux':
      return {
        config: {
          ...defaults,
          video_codec: readString(raw, 'video_codec') ?? 'copy',
          audio_codec: readString(raw, 'audio_codec') ?? 'copy',
          format: readString(raw, 'format'),
          crf: readNumber(raw, 'crf'),
          preset: readString(raw, 'preset'),
          hwaccel: readString(raw, 'hwaccel') ?? 'cpu',
          video_bitrate: readString(raw, 'video_bitrate'),
          audio_bitrate: readString(raw, 'audio_bitrate'),
          remove_input_on_success: readBoolean(raw, 'remove_input_on_success') ?? false
        },
        preservedConfig
      };
    case 'merge':
      return {
        config: {
          ...defaults,
          format: readString(raw, 'format'),
          output_path: readString(raw, 'output_path'),
          faststart: readBoolean(raw, 'faststart') ?? true,
          overwrite: readBoolean(raw, 'overwrite') ?? true,
          remove_input_on_success: readBoolean(raw, 'remove_input_on_success') ?? false,
          passthrough_non_video: readBoolean(raw, 'passthrough_non_video') ?? true
        },
        preservedConfig
      };
    case 'thumbnail':
      return {
        config: {
          ...defaults,
          timestamp_secs: readNumber(raw, 'timestamp_secs') ?? 10,
          width: readNumber(raw, 'width') ?? 320,
          quality: readNumber(raw, 'quality') ?? 2,
          preserve_resolution: readBoolean(raw, 'preserve_resolution') ?? false,
          filename_suffix: readString(raw, 'filename_suffix'),
          overwrite: readBoolean(raw, 'overwrite') ?? true
        },
        preservedConfig
      };
    case 'audio_extract':
      return {
        config: {
          format: readString(raw, 'format'),
          bitrate: readString(raw, 'bitrate'),
          sample_rate: readNumber(raw, 'sample_rate'),
          channels: readNumber(raw, 'channels')
        },
        preservedConfig
      };
    case 'archive': {
      const rawFormat = readString(raw, 'format');
      const format = rawFormat === 'tar.gz' ? 'targz' : (rawFormat ?? 'zip');
      return {
        config: {
          format,
          compression_level: readNumber(raw, 'compression_level') ?? 6
        },
        preservedConfig
      };
    }
    case 'metadata':
      return {
        config: {
          artist: readString(raw, 'artist'),
          title: readString(raw, 'title'),
          date: readString(raw, 'date'),
          album: readString(raw, 'album'),
          comment: readString(raw, 'comment')
        },
        preservedConfig
      };
    case 'danmaku_to_ass':
      return {
        config: {
          resolution_mode: readString(raw, 'resolution_mode'),
          width: readNumber(raw, 'width'),
          height: readNumber(raw, 'height'),
          font_name: readString(raw, 'font_name'),
          font_size: readNumber(raw, 'font_size'),
          opacity: readNumber(raw, 'opacity')
        },
        preservedConfig
      };
    case 'ass_burnin':
      return {
        config: {
          ...defaults,
          video_codec: readString(raw, 'video_codec') ?? 'h264',
          crf: readNumber(raw, 'crf') ?? 23,
          preset: readString(raw, 'preset') ?? 'veryfast',
          hwaccel: readString(raw, 'hwaccel') ?? 'cpu',
          fonts_dir: readString(raw, 'fonts_dir')
        },
        preservedConfig
      };
    case 'copy_move':
      return {
        config: {
          ...defaults,
          operation: readString(raw, 'operation') ?? 'copy',
          destination: readString(raw, 'destination'),
          overwrite: readBoolean(raw, 'overwrite') ?? false
        },
        preservedConfig
      };
    case 'strm':
      return {
        config: {
          destination: readString(raw, 'destination'),
          content: readString(raw, 'content')
        },
        preservedConfig
      };
    case 'delete':
      return {
        config: {
          max_retries: readNumber(raw, 'max_retries') ?? 3
        },
        preservedConfig
      };
  }
}

function optionalString(value: string | undefined): string | undefined {
  const trimmed = value?.trim();
  return trimmed ? trimmed : undefined;
}

function requireInteger(
  value: number | null | undefined,
  fallback: number,
  label: string,
  min: number,
  max?: number
): JsonBuildResult<number> {
  const resolved = value === undefined || value === null ? fallback : value;
  if (
    typeof resolved !== 'number' ||
    !Number.isInteger(resolved) ||
    resolved < min ||
    (max !== undefined && resolved > max)
  ) {
    const range = max === undefined ? `大于等于 ${min}` : `${min} 到 ${max}`;
    return { ok: false, error: `${label}必须是${range}的整数` };
  }
  return { ok: true, value: resolved };
}

function requireFiniteNumber(
  value: number | null | undefined,
  fallback: number,
  label: string,
  min: number
): JsonBuildResult<number> {
  const resolved = value === undefined || value === null ? fallback : value;
  if (typeof resolved !== 'number' || !Number.isFinite(resolved) || resolved < min) {
    return { ok: false, error: `${label}必须是不小于 ${min} 的数字` };
  }
  return { ok: true, value: resolved };
}

function optionalInteger(
  value: number | null | undefined,
  label: string,
  min: number,
  max: number
): JsonBuildResult<number | undefined> {
  if (value === undefined || value === null) {
    return { ok: true, value: undefined };
  }
  if (!Number.isInteger(value) || value < min || value > max) {
    return { ok: false, error: `${label}必须是 ${min} 到 ${max} 之间的整数` };
  }
  return { ok: true, value };
}

function requireOneOf<T extends string>(
  value: string | undefined,
  fallback: T,
  allowed: readonly T[],
  label: string
): JsonBuildResult<T> {
  const resolved = (value?.trim() || fallback) as T;
  if (!allowed.includes(resolved)) {
    return { ok: false, error: `${label}无效` };
  }
  return { ok: true, value: resolved };
}

export function processorConfigFromForm(
  processor: ProcessorKind,
  formConfig: ProcessorConfigFormValues | undefined,
  preservedConfig: unknown
): JsonBuildResult<Record<string, unknown>> {
  const base: Record<string, unknown> = isJsonObject(preservedConfig)
    ? { ...preservedConfig }
    : {};
  const config = formConfig ?? defaultProcessorConfig(processor);
  switch (processor) {
    case 'remux': {
      const videoCodec = optionalString(config.video_codec) ?? 'copy';
      const audioCodec = optionalString(config.audio_codec) ?? 'copy';
      const hwaccel = requireOneOf(
        config.hwaccel,
        'cpu',
        HWACCEL_OPTIONS.map((item) => item.value),
        '硬件加速'
      );
      if (!hwaccel.ok) return hwaccel;
      const crf = optionalInteger(config.crf, 'CRF', 0, 63);
      if (!crf.ok) return crf;
      return {
        ok: true,
        value: {
          ...base,
          video_codec: videoCodec,
          audio_codec: audioCodec,
          hwaccel: hwaccel.value,
          remove_input_on_success: config.remove_input_on_success ?? false,
          ...(optionalString(config.format) ? { format: optionalString(config.format) } : {}),
          ...(crf.value !== undefined ? { crf: crf.value } : {}),
          ...(optionalString(config.preset) ? { preset: optionalString(config.preset) } : {}),
          ...(optionalString(config.video_bitrate)
            ? { video_bitrate: optionalString(config.video_bitrate) }
            : {}),
          ...(optionalString(config.audio_bitrate)
            ? { audio_bitrate: optionalString(config.audio_bitrate) }
            : {})
        }
      };
    }
    case 'merge':
      return {
        ok: true,
        value: {
          ...base,
          faststart: config.faststart ?? true,
          overwrite: config.overwrite ?? true,
          remove_input_on_success: config.remove_input_on_success ?? false,
          passthrough_non_video: config.passthrough_non_video ?? true,
          ...(optionalString(config.format) ? { format: optionalString(config.format) } : {}),
          ...(optionalString(config.output_path)
            ? { output_path: optionalString(config.output_path) }
            : {})
        }
      };
    case 'thumbnail': {
      const timestamp = requireFiniteNumber(config.timestamp_secs, 10, '缩略图时间点', 0);
      if (!timestamp.ok) return timestamp;
      const preserveResolution = config.preserve_resolution ?? false;
      const width = requireInteger(
        config.width,
        320,
        '缩略图宽度',
        preserveResolution ? 0 : 1,
        16_384
      );
      if (!width.ok) return width;
      const quality = requireInteger(config.quality, 2, '缩略图质量', 1, 31);
      if (!quality.ok) return quality;
      return {
        ok: true,
        value: {
          ...base,
          timestamp_secs: timestamp.value,
          width: width.value,
          quality: quality.value,
          preserve_resolution: preserveResolution,
          overwrite: config.overwrite ?? true,
          ...(optionalString(config.filename_suffix)
            ? { filename_suffix: optionalString(config.filename_suffix) }
            : {})
        }
      };
    }
    case 'audio_extract': {
      const formatRaw = optionalString(config.format);
      if (formatRaw && !AUDIO_FORMAT_OPTIONS.some((item) => item.value === formatRaw)) {
        return { ok: false, error: '音频格式无效' };
      }
      const sampleRate = optionalInteger(config.sample_rate, '采样率', 8000, 192000);
      if (!sampleRate.ok) return sampleRate;
      const channels = optionalInteger(config.channels, '声道数', 1, 8);
      if (!channels.ok) return channels;
      return {
        ok: true,
        value: {
          ...base,
          ...(formatRaw ? { format: formatRaw } : {}),
          ...(optionalString(config.bitrate) ? { bitrate: optionalString(config.bitrate) } : {}),
          ...(sampleRate.value !== undefined ? { sample_rate: sampleRate.value } : {}),
          ...(channels.value !== undefined ? { channels: channels.value } : {})
        }
      };
    }
    case 'archive': {
      const format = requireOneOf(
        config.format,
        'zip',
        ['zip', 'targz'],
        '归档格式'
      );
      if (!format.ok) return format;
      const level = requireInteger(config.compression_level, 6, '压缩级别', 0, 9);
      if (!level.ok) return level;
      return {
        ok: true,
        value: {
          ...base,
          format: format.value,
          compression_level: level.value
        }
      };
    }
    case 'metadata':
      return {
        ok: true,
        value: {
          ...base,
          ...(optionalString(config.artist) ? { artist: optionalString(config.artist) } : {}),
          ...(optionalString(config.title) ? { title: optionalString(config.title) } : {}),
          ...(optionalString(config.date) ? { date: optionalString(config.date) } : {}),
          ...(optionalString(config.album) ? { album: optionalString(config.album) } : {}),
          ...(optionalString(config.comment) ? { comment: optionalString(config.comment) } : {})
        }
      };
    case 'danmaku_to_ass': {
      const width = optionalInteger(config.width, '宽度', 1, 16_384);
      if (!width.ok) return width;
      const height = optionalInteger(config.height, '高度', 1, 16_384);
      if (!height.ok) return height;
      const fontSize = optionalInteger(config.font_size, '字体大小', 1, 4096);
      if (!fontSize.ok) return fontSize;
      const opacity = optionalInteger(config.opacity, '不透明度', 1, 255);
      if (!opacity.ok) return opacity;
      const resolutionMode = optionalString(config.resolution_mode);
      if (
        resolutionMode &&
        !DANMAKU_RESOLUTION_MODE_OPTIONS.some((item) => item.value === resolutionMode)
      ) {
        return { ok: false, error: '分辨率模式无效' };
      }
      return {
        ok: true,
        value: {
          ...base,
          ...(resolutionMode ? { resolution_mode: resolutionMode } : {}),
          ...(width.value !== undefined ? { width: width.value } : {}),
          ...(height.value !== undefined ? { height: height.value } : {}),
          ...(optionalString(config.font_name) ? { font_name: optionalString(config.font_name) } : {}),
          ...(fontSize.value !== undefined ? { font_size: fontSize.value } : {}),
          ...(opacity.value !== undefined ? { opacity: opacity.value } : {})
        }
      };
    }
    case 'ass_burnin': {
      const videoCodec = optionalString(config.video_codec) ?? 'h264';
      if (videoCodec === 'copy') {
        return { ok: false, error: 'ASS 烧录需要视频编码器，不能使用复制（copy）' };
      }
      const crf = requireInteger(config.crf, 23, 'CRF', 0, 63);
      if (!crf.ok) return crf;
      const hwaccel = requireOneOf(
        config.hwaccel,
        'cpu',
        HWACCEL_OPTIONS.map((item) => item.value),
        '硬件加速'
      );
      if (!hwaccel.ok) return hwaccel;
      return {
        ok: true,
        value: {
          ...base,
          video_codec: videoCodec,
          crf: crf.value,
          preset: optionalString(config.preset) ?? 'veryfast',
          hwaccel: hwaccel.value,
          ...(optionalString(config.fonts_dir)
            ? { fonts_dir: optionalString(config.fonts_dir) }
            : {})
        }
      };
    }
    case 'copy_move': {
      const operation = requireOneOf(
        config.operation,
        'copy',
        ['copy', 'move'],
        '复制/移动操作'
      );
      if (!operation.ok) return operation;
      return {
        ok: true,
        value: {
          ...base,
          operation: operation.value,
          overwrite: config.overwrite ?? false,
          ...(optionalString(config.destination)
            ? { destination: optionalString(config.destination) }
            : {})
        }
      };
    }
    case 'strm':
      return {
        ok: true,
        value: {
          ...base,
          ...(optionalString(config.destination)
            ? { destination: optionalString(config.destination) }
            : {}),
          ...(optionalString(config.content) ? { content: optionalString(config.content) } : {})
        }
      };
    case 'delete': {
      const maxRetries = requireInteger(config.max_retries, 3, '删除重试次数', 0, 100);
      if (!maxRetries.ok) return maxRetries;
      return {
        ok: true,
        value: {
          ...base,
          max_retries: maxRetries.value
        }
      };
    }
    case 'execute': {
      const mode = config.execute_mode ?? 'shell';
      if (mode === 'shell') {
        const command = optionalString(config.command);
        if (!command) {
          return { ok: false, error: 'Shell 命令不能为空' };
        }
        return {
          ok: true,
          value: {
            ...base,
            command
          }
        };
      }
      const program = optionalString(config.program);
      if (!program) {
        return { ok: false, error: '可执行程序路径不能为空' };
      }
      const args = (config.args ?? []).map((item) => item.trim()).filter(Boolean);
      return {
        ok: true,
        value: {
          ...base,
          program,
          args
        }
      };
    }
  }
}
