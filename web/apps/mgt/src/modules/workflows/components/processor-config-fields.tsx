import {
  AutoComplete,
  Col,
  Form,
  Input,
  InputNumber,
  Row,
  Select,
  Switch
} from 'antd';
import type { ReactElement } from 'react';

import { StringListFormList } from '@/components/form-lists';

import {
  ARCHIVE_FORMAT_OPTIONS,
  AUDIO_CODEC_OPTIONS,
  AUDIO_FORMAT_OPTIONS,
  COPY_MOVE_OPERATION_OPTIONS,
  DANMAKU_RESOLUTION_MODE_OPTIONS,
  EXECUTE_MODE_OPTIONS,
  HWACCEL_OPTIONS,
  PRESET_OPTIONS,
  VIDEO_CODEC_OPTIONS
} from '../processor-config';
import type { ProcessorKind } from '../processor-config';

interface RetryPolicyFieldsProps {
  namePrefix: (string | number)[];
}

export function RetryPolicyFields({ namePrefix }: RetryPolicyFieldsProps): ReactElement {
  return (
    <Row gutter={16}>
      <Col xs={12} md={6}>
        <Form.Item name={[...namePrefix, 'maxAttempts']} label="最大尝试次数">
          <InputNumber min={1} max={32} precision={0} style={{ width: '100%' }} />
        </Form.Item>
      </Col>
      <Col xs={12} md={6}>
        <Form.Item name={[...namePrefix, 'initialDelayMs']} label="初始延迟（毫秒）">
          <InputNumber min={0} precision={0} style={{ width: '100%' }} />
        </Form.Item>
      </Col>
      <Col xs={12} md={6}>
        <Form.Item name={[...namePrefix, 'maxDelayMs']} label="最大延迟（毫秒）">
          <InputNumber min={0} precision={0} style={{ width: '100%' }} />
        </Form.Item>
      </Col>
      <Col xs={12} md={6}>
        <Form.Item name={[...namePrefix, 'multiplier']} label="退避倍率">
          <InputNumber min={1} max={10} step={0.1} style={{ width: '100%' }} />
        </Form.Item>
      </Col>
    </Row>
  );
}

interface ProcessorConfigFieldsProps {
  processor: ProcessorKind;
  configPrefix: (string | number)[];
}

export function ProcessorConfigFields({
  processor,
  configPrefix
}: ProcessorConfigFieldsProps): ReactElement {
  const form = Form.useFormInstance();
  const executeMode = Form.useWatch(
    [...configPrefix, 'execute_mode'],
    form
  ) as 'shell' | 'program' | undefined;

  const fieldName = (key: string): (string | number)[] => [...configPrefix, key];

  switch (processor) {
    case 'remux':
      return (
        <>
          <Row gutter={16}>
            <Col xs={24} md={8}>
              <Form.Item name={fieldName('video_codec')} label="视频编码">
                <AutoComplete options={VIDEO_CODEC_OPTIONS} placeholder="选择或输入编码器" />
              </Form.Item>
            </Col>
            <Col xs={24} md={8}>
              <Form.Item name={fieldName('audio_codec')} label="音频编码">
                <AutoComplete options={AUDIO_CODEC_OPTIONS} placeholder="选择或输入编码器" />
              </Form.Item>
            </Col>
            <Col xs={24} md={8}>
              <Form.Item name={fieldName('format')} label="输出容器格式">
                <Input placeholder="例如 mp4（可选）" />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={6}>
              <Form.Item name={fieldName('crf')} label="CRF（0–63）">
                <InputNumber min={0} max={63} precision={0} style={{ width: '100%' }} placeholder="可选" />
              </Form.Item>
            </Col>
            <Col xs={24} md={6}>
              <Form.Item name={fieldName('preset')} label="编码预设">
                <AutoComplete options={PRESET_OPTIONS} placeholder="例如 veryfast（可选）" />
              </Form.Item>
            </Col>
            <Col xs={24} md={6}>
              <Form.Item name={fieldName('hwaccel')} label="硬件加速">
                <Select options={HWACCEL_OPTIONS} />
              </Form.Item>
            </Col>
            <Col xs={24} md={6}>
              <Form.Item
                name={fieldName('remove_input_on_success')}
                label="成功后移除输入"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item name={fieldName('video_bitrate')} label="视频码率">
                <Input placeholder="例如 4000k（可选）" />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item name={fieldName('audio_bitrate')} label="音频码率">
                <Input placeholder="例如 128k（可选）" />
              </Form.Item>
            </Col>
          </Row>
        </>
      );
    case 'merge':
      return (
        <>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item name={fieldName('format')} label="输出容器格式">
                <Input placeholder="例如 mp4（可选）" />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item name={fieldName('output_path')} label="输出路径模板">
                <Input placeholder="例如 merged/{title}.mp4（可选）" />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name={fieldName('faststart')} label="faststart" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={fieldName('overwrite')} label="覆盖现有文件" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={fieldName('remove_input_on_success')}
                label="成功后移除输入"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={fieldName('passthrough_non_video')}
                label="透传非视频文件"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
          </Row>
        </>
      );
    case 'thumbnail':
      return (
        <>
          <Row gutter={16}>
            <Col xs={24} md={6}>
              <Form.Item name={fieldName('timestamp_secs')} label="截取时间点（秒）">
                <InputNumber min={0} step={0.1} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={6}>
              <Form.Item name={fieldName('width')} label="宽度（像素）">
                <InputNumber min={0} max={16_384} precision={0} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={6}>
              <Form.Item name={fieldName('quality')} label="质量（1–31）">
                <InputNumber min={1} max={31} precision={0} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={6}>
              <Form.Item name={fieldName('filename_suffix')} label="文件名后缀">
                <Input placeholder="例如 _thumb（可选）" />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item
                name={fieldName('preserve_resolution')}
                label="保持原始分辨率"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={fieldName('overwrite')} label="覆盖现有文件" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
          </Row>
        </>
      );
    case 'audio_extract':
      return (
        <Row gutter={16}>
          <Col xs={24} md={6}>
            <Form.Item name={fieldName('format')} label="音频格式">
              <Select allowClear placeholder="自动（可选）" options={AUDIO_FORMAT_OPTIONS} />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name={fieldName('bitrate')} label="码率">
              <Input placeholder="例如 192k（可选）" />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name={fieldName('sample_rate')} label="采样率（Hz）">
              <InputNumber
                min={8000}
                max={192000}
                precision={0}
                style={{ width: '100%' }}
                placeholder="8000–192000"
              />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name={fieldName('channels')} label="声道数">
              <InputNumber min={1} max={8} precision={0} style={{ width: '100%' }} placeholder="1–8" />
            </Form.Item>
          </Col>
        </Row>
      );
    case 'archive':
      return (
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item name={fieldName('format')} label="归档格式">
              <Select options={ARCHIVE_FORMAT_OPTIONS} />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item name={fieldName('compression_level')} label="压缩级别（0–9）">
              <InputNumber min={0} max={9} precision={0} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
        </Row>
      );
    case 'metadata':
      return (
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item name={fieldName('title')} label="标题">
              <Input placeholder="可选" />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item name={fieldName('artist')} label="作者 / 主播">
              <Input placeholder="可选" />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item name={fieldName('date')} label="日期">
              <Input placeholder="例如 2026-01-01（可选）" />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item name={fieldName('album')} label="专辑">
              <Input placeholder="可选" />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item name={fieldName('comment')} label="备注">
              <Input placeholder="可选" />
            </Form.Item>
          </Col>
        </Row>
      );
    case 'danmaku_to_ass':
      return (
        <>
          <Row gutter={16}>
            <Col xs={24} md={8}>
              <Form.Item name={fieldName('resolution_mode')} label="分辨率模式">
                <Select
                  allowClear
                  placeholder="自动（可选）"
                  options={DANMAKU_RESOLUTION_MODE_OPTIONS}
                />
              </Form.Item>
            </Col>
            <Col xs={12} md={8}>
              <Form.Item name={fieldName('width')} label="画布宽度">
                <InputNumber min={1} max={16_384} precision={0} style={{ width: '100%' }} placeholder="1920" />
              </Form.Item>
            </Col>
            <Col xs={12} md={8}>
              <Form.Item name={fieldName('height')} label="画布高度">
                <InputNumber min={1} max={16_384} precision={0} style={{ width: '100%' }} placeholder="1080" />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={8}>
              <Form.Item name={fieldName('font_name')} label="字体名称">
                <Input placeholder="例如 Microsoft YaHei" />
              </Form.Item>
            </Col>
            <Col xs={12} md={8}>
              <Form.Item name={fieldName('font_size')} label="字体大小">
                <InputNumber min={1} max={4096} precision={0} style={{ width: '100%' }} placeholder="38" />
              </Form.Item>
            </Col>
            <Col xs={12} md={8}>
              <Form.Item name={fieldName('opacity')} label="不透明度（1–255）">
                <InputNumber min={1} max={255} precision={0} style={{ width: '100%' }} placeholder="180" />
              </Form.Item>
            </Col>
          </Row>
        </>
      );
    case 'ass_burnin':
      return (
        <>
          <Row gutter={16}>
            <Col xs={24} md={8}>
              <Form.Item name={fieldName('video_codec')} label="视频编码">
                <AutoComplete
                  options={VIDEO_CODEC_OPTIONS.filter((item) => item.value !== 'copy')}
                  placeholder="选择或输入编码器"
                />
              </Form.Item>
            </Col>
            <Col xs={24} md={8}>
              <Form.Item name={fieldName('preset')} label="编码预设">
                <AutoComplete options={PRESET_OPTIONS} placeholder="例如 veryfast" />
              </Form.Item>
            </Col>
            <Col xs={24} md={8}>
              <Form.Item name={fieldName('hwaccel')} label="硬件加速">
                <Select options={HWACCEL_OPTIONS} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={8}>
              <Form.Item name={fieldName('crf')} label="CRF（0–63）">
                <InputNumber min={0} max={63} precision={0} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={16}>
              <Form.Item name={fieldName('fonts_dir')} label="字体目录">
                <Input placeholder="例如 /usr/share/fonts（可选）" />
              </Form.Item>
            </Col>
          </Row>
        </>
      );
    case 'copy_move':
      return (
        <Row gutter={16}>
          <Col xs={24} md={6}>
            <Form.Item name={fieldName('operation')} label="操作">
              <Select options={COPY_MOVE_OPERATION_OPTIONS} />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item name={fieldName('destination')} label="目标目录 / 路径模板">
              <Input placeholder="例如 /data/library/{platform}/{streamer}" />
            </Form.Item>
          </Col>
          <Col xs={12} md={6}>
            <Form.Item name={fieldName('overwrite')} label="覆盖现有文件" valuePropName="checked">
              <Switch />
            </Form.Item>
          </Col>
        </Row>
      );
    case 'strm':
      return (
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item name={fieldName('destination')} label="目标目录 / 路径模板">
              <Input placeholder="例如 /data/strm/{platform}/{streamer}" />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item name={fieldName('content')} label="STRM 内容模板">
              <Input placeholder="例如 /media/{filename}（可选，默认取输出路径）" />
            </Form.Item>
          </Col>
        </Row>
      );
    case 'delete':
      return (
        <Row gutter={16}>
          <Col xs={24} md={8}>
            <Form.Item name={fieldName('max_retries')} label="最大重试次数">
              <InputNumber min={0} max={100} precision={0} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
        </Row>
      );
    case 'execute':
      return (
        <>
          <Row gutter={16}>
            <Col xs={24} md={8}>
              <Form.Item name={fieldName('execute_mode')} label="执行模式">
                <Select options={EXECUTE_MODE_OPTIONS} />
              </Form.Item>
            </Col>
          </Row>
          {executeMode === 'program' ? (
            <>
              <Form.Item name={fieldName('program')} label="可执行程序">
                <Input placeholder="例如 /usr/local/bin/mytool" />
              </Form.Item>
              <Form.Item label="程序参数">
                <StringListFormList
                  name={[...configPrefix, 'args']}
                  addLabel="添加参数"
                  placeholder="例如 --input（每个参数一行）"
                />
              </Form.Item>
            </>
          ) : (
            <Form.Item
              name={fieldName('command')}
              label="Shell 命令"
              extra="支持 {input}、{output}、{manifest_json} 等占位符。"
            >
              <Input.TextArea rows={3} placeholder="例如 myscript.sh {input} {output}" />
            </Form.Item>
          )}
        </>
      );
  }
}
