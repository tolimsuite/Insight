import {
  ApartmentOutlined,
  ClockCircleOutlined,
  CloudServerOutlined,
  ControlOutlined,
  FileTextOutlined,
  GlobalOutlined,
  ProfileOutlined,
  TeamOutlined,
  ThunderboltOutlined
} from '@ant-design/icons';
import { PageContainer } from '@insight/site-ui';
import { Card, Col, Row, Typography } from 'antd';
import { Link } from '@umijs/max';
import type { ReactElement, ReactNode } from 'react';

interface ConfigSectionLink {
  key: string;
  title: string;
  description: string;
  to: string;
  icon: ReactNode;
}

const CONFIG_SECTION_LINKS: ConfigSectionLink[] = [
  {
    key: 'global',
    title: '全局配置',
    description: '默认录制、弹幕、并发与通知配置',
    to: '/config/global',
    icon: <ControlOutlined />
  },
  {
    key: 'templates',
    title: '配置模板',
    description: '可复用的配置模板与平台限制',
    to: '/config/templates',
    icon: <FileTextOutlined />
  },
  {
    key: 'platforms',
    title: '平台覆盖',
    description: '按平台覆盖全局配置',
    to: '/config/platforms',
    icon: <GlobalOutlined />
  },
  {
    key: 'rooms',
    title: '房间覆盖',
    description: '绑定模板与房间级配置补丁',
    to: '/config/rooms',
    icon: <ApartmentOutlined />
  },
  {
    key: 'schedules',
    title: '录制时段',
    description: '每周窗口与 Cron 录制计划',
    to: '/config/schedules',
    icon: <ClockCircleOutlined />
  },
  {
    key: 'proxies',
    title: '代理',
    description: '已保存的访问代理',
    to: '/config/proxies',
    icon: <CloudServerOutlined />
  },
  {
    key: 'accounts',
    title: '平台账号',
    description: '账号凭据、用途与账号池',
    to: '/config/accounts',
    icon: <TeamOutlined />
  },
  {
    key: 'effective',
    title: '生效配置预览',
    description: '按平台、房间或模板解析结果',
    to: '/config/effective',
    icon: <ProfileOutlined />
  },
  {
    key: 'engines',
    title: '引擎设置',
    description: '录制与下载引擎配置档案',
    to: '/config/engines',
    icon: <ThunderboltOutlined />
  }
];

export default function ConfigPage(): ReactElement {
  return (
    <PageContainer
      title="配置中心"
      subTitle="管理全局配置、模板、平台与房间覆盖、录制时段、代理和平台账号"
    >
      <Row gutter={[16, 16]}>
        {CONFIG_SECTION_LINKS.map((item) => (
          <Col key={item.key} xs={24} sm={12} lg={8} xl={6}>
            <Link to={item.to}>
              <Card hoverable style={{ height: '100%' }}>
                <Card.Meta
                  avatar={<span style={{ fontSize: 22 }}>{item.icon}</span>}
                  title={item.title}
                  description={
                    <Typography.Text type="secondary">{item.description}</Typography.Text>
                  }
                />
              </Card>
            </Link>
          </Col>
        ))}
      </Row>
    </PageContainer>
  );
}
