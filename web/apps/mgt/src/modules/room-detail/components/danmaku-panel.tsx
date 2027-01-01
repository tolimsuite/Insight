import { DownloadOutlined, ReloadOutlined } from '@ant-design/icons';
import type {
  DanmakuMessageResponse,
  DanmakuStatisticsResponse,
  LiveSessionResponse
} from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import {
  App,
  Button,
  Card,
  Col,
  Collapse,
  Empty,
  Form,
  Input,
  InputNumber,
  Row,
  Select,
  Skeleton,
  Space,
  Statistic,
  Switch,
  Table,
  Tag,
  Typography
} from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { StringListFormList } from '@/components/form-lists';
import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import {
  ASS_SCROLL_SPEED_OPTIONS,
  assOptionsFormToDto,
  danmakuKindColor,
  danmakuKindLabel,
  defaultAssOptionsFormValues,
  formatMilliYuan
} from '../danmaku-model';
import type { AssOptionsFormValues } from '../danmaku-model';

interface DanmakuPanelProps {
  roomId: string;
  sessions: LiveSessionResponse[];
}

interface AssFormValues {
  options: AssOptionsFormValues;
}

function saveBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  URL.revokeObjectURL(url);
}

function sessionLabel(session: LiveSessionResponse): string {
  const started = formatDateTime(session.startedAt);
  return session.endedAt ? `${started} · 已结束` : `${started} · 进行中`;
}

export function DanmakuPanel({ roomId, sessions }: DanmakuPanelProps): ReactElement {
  const { message } = App.useApp();
  const [assForm] = Form.useForm<AssFormValues>();
  const [liveSessionId, setLiveSessionId] = useState<string | undefined>();
  const [statistics, setStatistics] = useState<DanmakuStatisticsResponse>();
  const [statsLoading, setStatsLoading] = useState(true);
  const [statsError, setStatsError] = useState<string>();
  const [messages, setMessages] = useState<DanmakuMessageResponse[]>([]);
  const [messagesTotal, setMessagesTotal] = useState(0);
  const [messagesPage, setMessagesPage] = useState(1);
  const [messagesSize, setMessagesSize] = useState(20);
  const [messagesLoading, setMessagesLoading] = useState(true);
  const [messagesError, setMessagesError] = useState<string>();
  const [exporting, setExporting] = useState(false);
  const [generating, setGenerating] = useState(false);
  const [assContent, setAssContent] = useState('');

  const loadStatistics = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setStatsLoading(true);
      }
      try {
        const response = await apiClient.danmaku.getRoomDanmakuStatistics({
          id: roomId,
          liveSessionId: liveSessionId || undefined,
          topWords: 12,
          topGifts: 5,
          maxHighlights: 5
        });
        setStatistics(response.data);
        setStatsError(undefined);
      } catch (reason) {
        setStatsError(getApiErrorMessage(reason, '无法加载弹幕统计。'));
      } finally {
        setStatsLoading(false);
      }
    },
    [liveSessionId, roomId]
  );

  useEffect(() => {
    void loadStatistics();
  }, [loadStatistics]);

  const loadMessages = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setMessagesLoading(true);
      }
      try {
        const response = await apiClient.danmaku.listRoomDanmakuMessages({
          id: roomId,
          page: messagesPage,
          size: messagesSize,
          liveSessionId: liveSessionId || undefined
        });
        setMessages(response.data.items);
        setMessagesTotal(response.data.total);
        setMessagesError(undefined);
      } catch (reason) {
        setMessagesError(getApiErrorMessage(reason, '无法加载弹幕消息。'));
      } finally {
        setMessagesLoading(false);
      }
    },
    [liveSessionId, messagesPage, messagesSize, roomId]
  );

  useEffect(() => {
    void loadMessages();
  }, [loadMessages]);

  useErrorNotification({
    key: 'mgt-room-danmaku-stats-error',
    title: '弹幕统计加载失败',
    error: statsError,
    onRetry: () => void loadStatistics()
  });
  useErrorNotification({
    key: 'mgt-room-danmaku-messages-error',
    title: '弹幕消息加载失败',
    error: messagesError,
    onRetry: () => void loadMessages()
  });

  const handleExport = async (): Promise<void> => {
    setExporting(true);
    try {
      const response = await apiClient.danmaku.exportRoomDanmaku(
        { id: roomId, liveSessionId: liveSessionId || undefined },
        { responseType: 'blob' }
      );
      const raw: unknown = response.data;
      const blob =
        raw instanceof Blob
          ? raw
          : new Blob([String(raw ?? '')], { type: 'application/xml;charset=utf-8' });
      saveBlob(blob, `room-${roomId}-danmaku.xml`);
      message.success('弹幕 XML 已导出');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '导出弹幕失败，请稍后重试。'));
    } finally {
      setExporting(false);
    }
  };

  const handleGenerateAss = async (): Promise<void> => {
    let values: AssFormValues;
    try {
      values = await assForm.validateFields();
    } catch {
      return;
    }
    const options = assOptionsFormToDto(values.options);
    if (!options.ok) {
      message.error(options.error);
      return;
    }
    setGenerating(true);
    try {
      const response = await apiClient.danmaku.convertRoomDanmakuToAss({
        id: roomId,
        danmakuAssRequest: {
          liveSessionId: liveSessionId || null,
          options: options.value
        }
      });
      setAssContent(response.data.content);
      message.success('ASS 字幕已生成');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '生成 ASS 字幕失败，请检查选项。'));
    } finally {
      setGenerating(false);
    }
  };

  const handleDownloadAss = (): void => {
    if (!assContent) {
      return;
    }
    saveBlob(
      new Blob([assContent], { type: 'text/plain;charset=utf-8' }),
      `room-${roomId}-danmaku.ass`
    );
  };

  const messageColumns: TableProps<DanmakuMessageResponse>['columns'] = [
    {
      title: '接收时间',
      dataIndex: 'receivedAt',
      width: 180,
      render: (value: string) => formatDateTime(value)
    },
    {
      title: '类型',
      dataIndex: 'kind',
      width: 100,
      render: (value: string) => (
        <Tag color={danmakuKindColor(value)}>{danmakuKindLabel(value)}</Tag>
      )
    },
    {
      title: '发送者',
      dataIndex: 'username',
      width: 150,
      render: (value: string | null | undefined) => value || '—'
    },
    {
      title: '内容',
      dataIndex: 'content',
      ellipsis: true
    },
    {
      title: '礼物 / 价值',
      key: 'gift',
      width: 180,
      render: (_, item) => {
        if (!item.giftName && item.priceMilliYuan === null && item.priceMilliYuan === undefined) {
          return '—';
        }
        return [item.giftName, item.giftCount ? `×${item.giftCount}` : undefined, item.priceMilliYuan ? formatMilliYuan(item.priceMilliYuan) : undefined]
          .filter(Boolean)
          .join(' ');
      }
    }
  ];

  return (
    <div>
      <Card
        title="弹幕概览"
        extra={
          <Space wrap>
            <Select
              allowClear
              style={{ width: 280 }}
              placeholder="全部场次"
              value={liveSessionId}
              options={sessions.map((session) => ({
                value: session.id,
                label: sessionLabel(session)
              }))}
              onChange={(value: string | undefined) => {
                setLiveSessionId(value);
                setMessagesPage(1);
                setAssContent('');
              }}
            />
            <Button
              icon={<ReloadOutlined />}
              loading={statsLoading}
              onClick={() => void loadStatistics()}
            >
              刷新统计
            </Button>
            <Button
              icon={<DownloadOutlined />}
              loading={exporting}
              onClick={() => void handleExport()}
            >
              导出 XML
            </Button>
          </Space>
        }
      >
        {statsLoading && !statistics ? (
          <Skeleton active paragraph={{ rows: 4 }} />
        ) : statistics ? (
          <>
            <Row gutter={[16, 16]}>
              <Col xs={12} md={6} xl={3}>
                <Statistic title="总消息" value={statistics.totalCount} />
              </Col>
              <Col xs={12} md={6} xl={3}>
                <Statistic title="聊天" value={statistics.chatCount} />
              </Col>
              <Col xs={12} md={6} xl={3}>
                <Statistic title="礼物" value={statistics.giftCount} />
              </Col>
              <Col xs={12} md={6} xl={3}>
                <Statistic title="SuperChat" value={statistics.superChatCount} />
              </Col>
              <Col xs={12} md={6} xl={3}>
                <Statistic title="独立发言人" value={statistics.uniqueSenders} />
              </Col>
              <Col xs={12} md={6} xl={3}>
                <Statistic title="峰值活跃" value={statistics.activeViewerEstimate} />
              </Col>
              <Col xs={12} md={6} xl={3}>
                <Statistic title="礼物总额" value={formatMilliYuan(statistics.totalGiftValueMilliYuan)} />
              </Col>
              <Col xs={12} md={6} xl={3}>
                <Statistic title="SuperChat 总额" value={formatMilliYuan(statistics.totalSuperChatValueMilliYuan)} />
              </Col>
            </Row>
            {statistics.topWords.length > 0 ? (
              <div style={{ marginTop: 16 }}>
                <Typography.Text strong>高频词</Typography.Text>
                <div style={{ marginTop: 8 }}>
                  <Space size={[4, 8]} wrap>
                    {statistics.topWords.map((item) => (
                      <Tag key={item.word}>
                        {item.word} × {item.count}
                      </Tag>
                    ))}
                  </Space>
                </div>
              </div>
            ) : null}
            {statistics.topGifts.length > 0 ? (
              <div style={{ marginTop: 12 }}>
                <Typography.Text strong>礼物与上舰</Typography.Text>
                <div style={{ marginTop: 6, display: 'flex', flexDirection: 'column', gap: 4 }}>
                  {statistics.topGifts.map((item) => (
                    <Typography.Text key={item.name}>
                      {item.name} × {item.count} · {formatMilliYuan(item.totalValueMilliYuan)}
                    </Typography.Text>
                  ))}
                </div>
              </div>
            ) : null}
            {statistics.highEnergyMoments.length > 0 ? (
              <div style={{ marginTop: 12 }}>
                <Typography.Text strong>高能时刻</Typography.Text>
                <div style={{ marginTop: 6 }}>
                  <Space size={[8, 8]} wrap>
                    {statistics.highEnergyMoments.map((item) => (
                      <Tag key={item.minuteStart}>
                        {formatDateTime(item.minuteStart)} · {item.messageCount} 条 ·{' '}
                        {item.uniqueSenders} 人
                      </Tag>
                    ))}
                  </Space>
                </div>
              </div>
            ) : null}
          </>
        ) : (
          <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无弹幕统计数据" />
        )}
      </Card>

      <Card title="ASS 字幕转换" style={{ marginTop: 16 }}>
        <Form
          form={assForm}
          layout="vertical"
          initialValues={{ options: defaultAssOptionsFormValues() }}
        >
          <Collapse
            defaultActiveKey={['basic']}
            items={[
              {
                key: 'basic',
                label: '基础与字体',
                forceRender: true,
                children: (
                  <>
                    <Row gutter={16}>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'width']} label="画布宽度">
                          <InputNumber min={1} max={100000} precision={0} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'height']} label="画布高度">
                          <InputNumber min={1} max={100000} precision={0} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'fontName']} label="字体名称">
                          <Input placeholder="Microsoft YaHei" />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'fontSize']} label="字体大小">
                          <InputNumber min={1} max={4096} precision={0} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                    </Row>
                    <Row gutter={16}>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'opacity']} label="文字不透明度（1–255）">
                          <InputNumber min={1} max={255} precision={0} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'scrollSpeed']} label="滚动速度策略">
                          <Select options={ASS_SCROLL_SPEED_OPTIONS} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'scrollTimeSecs']} label="滚动时长（秒）">
                          <InputNumber min={0.1} step={0.5} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'fixTimeSecs']} label="固定弹幕时长（秒）">
                          <InputNumber min={0.1} step={0.5} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                    </Row>
                    <Row gutter={16}>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'density']} label="密度模式" extra="-1 不重叠，0 不限">
                          <InputNumber min={-1} precision={0} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'displayArea']} label="显示区域占比" extra="(0, 1]">
                          <InputNumber min={0.01} max={1} step={0.05} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'scrollArea']} label="滚动区域占比" extra="(0, 1]">
                          <InputNumber min={0.01} max={1} step={0.05} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item name={['options', 'giftMinPrice']} label="礼物卡片最低金额（元）">
                          <InputNumber min={0} step={1} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                    </Row>
                    <Row gutter={16}>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'showUsernames']}
                          label="显示发送者昵称"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'showMsgbox']}
                          label="显示礼物 / SC 卡片"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                    </Row>
                  </>
                )
              },
              {
                key: 'blocking',
                label: '屏蔽与输出',
                forceRender: true,
                children: (
                  <>
                    <Row gutter={16}>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'blockR2l']}
                          label="屏蔽右向左滚动"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'blockL2r']}
                          label="屏蔽左向右滚动"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'blockTop']}
                          label="屏蔽顶部弹幕"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'blockBottom']}
                          label="屏蔽底部弹幕"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                    </Row>
                    <Row gutter={16}>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'blockSpecial']}
                          label="屏蔽特殊弹幕"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'blockColor']}
                          label="屏蔽彩色弹幕"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'blockRepeat']}
                          label="屏蔽重复弹幕"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'blacklistRegex']}
                          label="黑名单按正则解析"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                    </Row>
                    <Row gutter={16}>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'saveBlocked']}
                          label="保留被屏蔽弹幕为注释"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6}>
                        <Form.Item
                          name={['options', 'writeUtf8Bom']}
                          label="写入 UTF-8 BOM"
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Col>
                    </Row>
                    <Form.Item label="黑名单规则">
                      <StringListFormList
                        name={['options', 'blacklistRules']}
                        addLabel="添加黑名单规则"
                        placeholder="UID、用户名、关键词或正则"
                        emptyText="未设置黑名单规则"
                      />
                    </Form.Item>
                  </>
                )
              }
            ]}
          />
          <Space wrap style={{ marginTop: 16 }}>
            <Button type="primary" loading={generating} onClick={() => void handleGenerateAss()}>
              生成 ASS 字幕
            </Button>
            <Button icon={<DownloadOutlined />} disabled={!assContent} onClick={handleDownloadAss}>
              下载 ASS 文件
            </Button>
          </Space>
        </Form>
        {assContent ? (
          <Input.TextArea
            readOnly
            style={{ marginTop: 16, fontFamily: 'monospace' }}
            rows={12}
            value={assContent}
          />
        ) : null}
      </Card>

      <Card
        title="弹幕消息"
        style={{ marginTop: 16 }}
        extra={
          <Button
            icon={<ReloadOutlined />}
            loading={messagesLoading}
            onClick={() => void loadMessages()}
          >
            刷新消息
          </Button>
        }
      >
        <Table<DanmakuMessageResponse>
          rowKey="id"
          size="small"
          loading={messagesLoading}
          dataSource={messages}
          columns={messageColumns}
          scroll={{ x: 900 }}
          locale={{
            emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无弹幕消息" />
          }}
          pagination={{
            current: messagesPage,
            pageSize: messagesSize,
            total: messagesTotal,
            showSizeChanger: true,
            onChange: (nextPage, nextSize) => {
              setMessagesPage(nextSize === messagesSize ? nextPage : 1);
              setMessagesSize(nextSize);
            }
          }}
        />
      </Card>
    </div>
  );
}
