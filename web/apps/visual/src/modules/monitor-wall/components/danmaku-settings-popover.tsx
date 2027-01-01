import { SettingOutlined } from '@ant-design/icons';
import { Button, Checkbox, Flex, Input, Popover, Segmented, Slider, Switch, Typography } from 'antd';
import type { ReactElement, ReactNode } from 'react';

import {
  resetDanmakuSettings,
  setDanmakuSettings,
  useDanmakuSettings
} from '../hooks/use-danmaku-settings';
import {
  DANMAKU_DISPLAY_AREAS,
  DANMAKU_KINDS,
  DANMAKU_KIND_LABEL
} from '../model';
import type { DanmakuConnectionState, DanmakuKind } from '../model';

const CONNECTION_LABEL: Record<DanmakuConnectionState, string> = {
  connecting: '连接中',
  open: '已连接',
  reconnecting: '重连中',
  closed: '未连接'
};

function SettingRow({ label, children }: { label: ReactNode; children: ReactNode }): ReactElement {
  return (
    <Flex justify="space-between" align="center" gap={12}>
      <Typography.Text style={{ fontSize: 13 }}>{label}</Typography.Text>
      {children}
    </Flex>
  );
}

function SliderSetting({
  label,
  value,
  min,
  max,
  step,
  suffix,
  onChange
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  suffix: string;
  onChange: (value: number) => void;
}): ReactElement {
  return (
    <div>
      <Flex justify="space-between" align="center" gap={8}>
        <Typography.Text style={{ fontSize: 13 }}>{label}</Typography.Text>
        <Typography.Text type="secondary" style={{ fontSize: 12, fontVariantNumeric: 'tabular-nums' }}>
          {value}
          {suffix}
        </Typography.Text>
      </Flex>
      <Slider
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={onChange}
        aria-label={label}
        style={{ margin: '2px 0 0' }}
      />
    </div>
  );
}

interface DanmakuSettingsPopoverProps {
  mode: 'live' | 'recording';
  connectionState?: DanmakuConnectionState;
}

export function DanmakuSettingsPopover({
  mode,
  connectionState
}: DanmakuSettingsPopoverProps): ReactElement {
  const settings = useDanmakuSettings();

  const content = (
    <div style={{ width: 272, maxHeight: 'min(70vh, 540px)', overflowY: 'auto' }}>
      <Flex vertical gap={10}>
        {mode === 'live' && connectionState && (
          <SettingRow label="直播弹幕连接">
            <Typography.Text type="secondary" style={{ fontSize: 12 }}>
              {CONNECTION_LABEL[connectionState]}
            </Typography.Text>
          </SettingRow>
        )}
        <SettingRow label="显示弹幕">
          <Switch
            size="small"
            checked={settings.visible}
            onChange={(checked) => setDanmakuSettings({ visible: checked })}
            aria-label="显示弹幕"
          />
        </SettingRow>
        <SliderSetting
          label="不透明度"
          value={Math.round(settings.opacity * 100)}
          min={20}
          max={100}
          step={5}
          suffix="%"
          onChange={(value) => setDanmakuSettings({ opacity: value / 100 })}
        />
        <SliderSetting
          label="字体大小"
          value={settings.fontSize}
          min={12}
          max={28}
          step={1}
          suffix="px"
          onChange={(value) => setDanmakuSettings({ fontSize: value })}
        />
        <SliderSetting
          label="滚动速度"
          value={settings.speed}
          min={40}
          max={240}
          step={10}
          suffix="px/s"
          onChange={(value) => setDanmakuSettings({ speed: value })}
        />
        <div>
          <Typography.Text style={{ fontSize: 13, display: 'block', marginBottom: 4 }}>
            显示区域
          </Typography.Text>
          <Segmented
            size="small"
            block
            value={settings.area}
            options={DANMAKU_DISPLAY_AREAS.map((area) => ({
              label: area === 1 ? '全屏' : `${Math.round(area * 4)}/4`,
              value: area
            }))}
            onChange={(value) => {
              if (
                typeof value === 'number' &&
                (DANMAKU_DISPLAY_AREAS as readonly number[]).includes(value)
              ) {
                setDanmakuSettings({ area: value as (typeof DANMAKU_DISPLAY_AREAS)[number] });
              }
            }}
            aria-label="弹幕显示区域"
          />
        </div>
        <div>
          <Typography.Text style={{ fontSize: 13, display: 'block', marginBottom: 4 }}>
            屏蔽类型
          </Typography.Text>
          <Checkbox.Group<DanmakuKind>
            value={settings.blockedKinds}
            onChange={(values) => setDanmakuSettings({ blockedKinds: values })}
            options={DANMAKU_KINDS.map((kind) => ({
              label: `屏蔽${DANMAKU_KIND_LABEL[kind]}`,
              value: kind
            }))}
            style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', rowGap: 4 }}
          />
        </div>
        <SettingRow label="合并 10 秒内重复弹幕">
          <Switch
            size="small"
            checked={settings.mergeDuplicates}
            onChange={(checked) => setDanmakuSettings({ mergeDuplicates: checked })}
            aria-label="合并 10 秒内重复弹幕"
          />
        </SettingRow>
        <div>
          <Typography.Text style={{ fontSize: 13, display: 'block', marginBottom: 4 }}>
            屏蔽关键词
          </Typography.Text>
          <Input.TextArea
            rows={2}
            value={settings.blockedKeywordsText}
            onChange={(event) => setDanmakuSettings({ blockedKeywordsText: event.target.value })}
            placeholder="每行或逗号分隔，包含即屏蔽"
            aria-label="屏蔽关键词"
          />
        </div>
        <div>
          <Typography.Text style={{ fontSize: 13, display: 'block', marginBottom: 4 }}>
            屏蔽用户名
          </Typography.Text>
          <Input.TextArea
            rows={2}
            value={settings.blockedUsernamesText}
            onChange={(event) => setDanmakuSettings({ blockedUsernamesText: event.target.value })}
            placeholder="每行或逗号分隔，完整匹配"
            aria-label="屏蔽用户名"
          />
        </div>
        <SettingRow label="悬停暂停">
          <Switch
            size="small"
            checked={settings.hoverPause}
            onChange={(checked) => setDanmakuSettings({ hoverPause: checked })}
            aria-label="悬停暂停"
          />
        </SettingRow>
        {mode === 'recording' && (
          <SettingRow label="显示弹幕热度条">
            <Switch
              size="small"
              checked={settings.showHeatBar}
              onChange={(checked) => setDanmakuSettings({ showHeatBar: checked })}
              aria-label="显示弹幕热度条"
            />
          </SettingRow>
        )}
        <Flex justify="flex-end">
          <Button size="small" onClick={resetDanmakuSettings}>
            恢复默认
          </Button>
        </Flex>
      </Flex>
    </div>
  );

  return (
    <Popover content={content} title="弹幕设置" trigger="click" placement="bottomRight">
      <Button
        type="text"
        size="small"
        shape="circle"
        icon={<SettingOutlined />}
        aria-label="弹幕设置"
        title="弹幕设置"
        style={{
          position: 'absolute',
          top: 10,
          right: 10,
          zIndex: 4,
          color: 'var(--insight-stage-text)',
          background: 'color-mix(in srgb, var(--insight-stage-bg) 58%, transparent)',
          border: '1px solid color-mix(in srgb, var(--insight-stage-text) 24%, transparent)'
        }}
      />
    </Popover>
  );
}
