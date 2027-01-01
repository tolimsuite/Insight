import { describe, expect, test } from 'bun:test';

import {
  defaultProcessorConfig,
  processorConfigFromForm,
  processorConfigToForm
} from '../src/modules/workflows/processor-config';

describe('processor config conversions', () => {
  test('round-trips and preserves unknown remux config keys', () => {
    const form = processorConfigToForm('remux', {
      format: 'mp4',
      video_codec: 'h264',
      audio_codec: 'aac',
      crf: 20,
      preset: 'fast',
      hwaccel: 'nvenc',
      video_bitrate: '4000k',
      custom_filter: 'sharp'
    });
    expect(form.config).toMatchObject({
      format: 'mp4',
      video_codec: 'h264',
      audio_codec: 'aac',
      crf: 20,
      hwaccel: 'nvenc',
      remove_input_on_success: false
    });
    expect(form.preservedConfig).toEqual({ custom_filter: 'sharp' });
    const built = processorConfigFromForm('remux', form.config, form.preservedConfig);
    expect(built).toEqual({
      ok: true,
      value: {
        custom_filter: 'sharp',
        video_codec: 'h264',
        audio_codec: 'aac',
        hwaccel: 'nvenc',
        remove_input_on_success: false,
        format: 'mp4',
        crf: 20,
        preset: 'fast',
        video_bitrate: '4000k'
      }
    });
    expect(
      processorConfigFromForm('remux', { ...form.config, hwaccel: 'invalid' }, undefined).ok
    ).toBe(false);
  });

  test('supports merge, thumbnail, audio extract and archive configs', () => {
    expect(
      processorConfigFromForm(
        'merge',
        {
          format: 'mp4',
          output_path: 'out/{title}.mp4',
          faststart: true,
          overwrite: false,
          remove_input_on_success: true,
          passthrough_non_video: false
        },
        { merge_chat: true }
      )
    ).toEqual({
      ok: true,
      value: {
        merge_chat: true,
        format: 'mp4',
        output_path: 'out/{title}.mp4',
        faststart: true,
        overwrite: false,
        remove_input_on_success: true,
        passthrough_non_video: false
      }
    });
    expect(
      processorConfigFromForm(
        'thumbnail',
        {
          timestamp_secs: 3.5,
          width: 480,
          quality: 4,
          preserve_resolution: false,
          filename_suffix: '_thumb',
          overwrite: true
        },
        undefined
      ).ok
    ).toBe(true);
    expect(
      processorConfigFromForm(
        'thumbnail',
        { ...defaultProcessorConfig('thumbnail'), quality: 40 },
        undefined
      ).ok
    ).toBe(false);
    expect(
      processorConfigFromForm(
        'audio_extract',
        { format: 'mp3', bitrate: '192k', sample_rate: 44100, channels: 2 },
        undefined
      )
    ).toEqual({
      ok: true,
      value: { format: 'mp3', bitrate: '192k', sample_rate: 44100, channels: 2 }
    });
    expect(
      processorConfigFromForm('audio_extract', { sample_rate: 1000 }, undefined).ok
    ).toBe(false);
    expect(
      processorConfigFromForm(
        'archive',
        { format: 'targz', compression_level: 9 },
        undefined
      )
    ).toEqual({ ok: true, value: { format: 'targz', compression_level: 9 } });
    expect(
      processorConfigFromForm('archive', { format: 'zip', compression_level: 10 }, undefined).ok
    ).toBe(false);
    expect(processorConfigToForm('archive', { format: 'tar.gz' }).config.format).toBe('targz');
  });

  test('supports metadata, danmaku to ass and ass burn-in configs', () => {
    expect(
      processorConfigFromForm(
        'metadata',
        {
          title: '标题',
          artist: '主播',
          date: '2026-01-01',
          album: '专辑',
          comment: '备注'
        },
        { custom: { keep: true } }
      )
    ).toEqual({
      ok: true,
      value: {
        custom: { keep: true },
        artist: '主播',
        title: '标题',
        date: '2026-01-01',
        album: '专辑',
        comment: '备注'
      }
    });
    expect(
      processorConfigFromForm(
        'danmaku_to_ass',
        {
          resolution_mode: 'fixed',
          width: 1920,
          height: 1080,
          font_name: 'Microsoft YaHei',
          font_size: 38,
          opacity: 180
        },
        undefined
      ).ok
    ).toBe(true);
    expect(
      processorConfigFromForm('danmaku_to_ass', { opacity: 0 }, undefined).ok
    ).toBe(false);
    expect(
      processorConfigFromForm(
        'ass_burnin',
        {
          video_codec: 'h264',
          crf: 23,
          preset: 'veryfast',
          hwaccel: 'cpu',
          fonts_dir: '/fonts'
        },
        { audio_codec: 'copy' }
      )
    ).toEqual({
      ok: true,
      value: {
        audio_codec: 'copy',
        video_codec: 'h264',
        crf: 23,
        preset: 'veryfast',
        hwaccel: 'cpu',
        fonts_dir: '/fonts'
      }
    });
    expect(
      processorConfigFromForm('ass_burnin', { video_codec: 'copy' }, undefined).ok
    ).toBe(false);
  });

  test('supports copy/move, strm, delete and execute configs', () => {
    expect(
      processorConfigFromForm(
        'copy_move',
        { operation: 'move', destination: '/dest', overwrite: true },
        { create_dirs: true }
      )
    ).toEqual({
      ok: true,
      value: { create_dirs: true, operation: 'move', overwrite: true, destination: '/dest' }
    });
    expect(
      processorConfigFromForm(
        'strm',
        { destination: '/strm', content: '/media/{filename}' },
        undefined
      )
    ).toEqual({
      ok: true,
      value: { destination: '/strm', content: '/media/{filename}' }
    });
    expect(
      processorConfigFromForm('delete', { max_retries: 5 }, { retry_delay_ms: 100 })
    ).toEqual({
      ok: true,
      value: { retry_delay_ms: 100, max_retries: 5 }
    });

    const shellFromString = processorConfigToForm('execute', 'echo hi');
    expect(shellFromString.config).toMatchObject({
      execute_mode: 'shell',
      command: 'echo hi'
    });
    expect(
      processorConfigFromForm(
        'execute',
        shellFromString.config,
        shellFromString.preservedConfig
      )
    ).toEqual({ ok: true, value: { command: 'echo hi' } });

    const program = processorConfigToForm('execute', {
      program: '/usr/bin/tool',
      args: ['--input', '{input}'],
      timeout_secs: 30
    });
    expect(program.preservedConfig).toEqual({ timeout_secs: 30 });
    expect(
      processorConfigFromForm('execute', program.config, program.preservedConfig)
    ).toEqual({
      ok: true,
      value: {
        timeout_secs: 30,
        program: '/usr/bin/tool',
        args: ['--input', '{input}']
      }
    });
    expect(
      processorConfigFromForm(
        'execute',
        { execute_mode: 'program', program: ' ', args: [] },
        undefined
      ).ok
    ).toBe(false);
    expect(processorConfigFromForm('execute', { command: '' }, undefined).ok).toBe(false);
  });

  test('provides sensible defaults for every processor kind', () => {
    for (const processor of [
      'remux',
      'merge',
      'thumbnail',
      'audio_extract',
      'archive',
      'metadata',
      'danmaku_to_ass',
      'ass_burnin',
      'copy_move',
      'strm',
      'delete',
      'execute'
    ] as const) {
      const defaults = defaultProcessorConfig(processor);
      expect(defaults).toBeDefined();
    }
  });
});
