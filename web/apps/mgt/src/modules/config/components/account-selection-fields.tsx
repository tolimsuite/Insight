import type { PlatformAccountResponse } from '@insight/api-client';
import { Checkbox, Col, Form, InputNumber, Row, Select, Switch, Typography } from 'antd';
import type { ReactElement } from 'react';

import { platformLabel } from '@/utils/platforms';

import {
  ACCOUNT_PURPOSE_OPTIONS,
  ACCOUNT_SELECTION_MODE_OPTIONS,
  ACCOUNT_SELECTION_POLICY_OPTIONS
} from '../model';
import type { AccountPurposeKey, AccountSelectionMode } from '../model';

interface AccountSelectionFieldsProps {
  accounts: PlatformAccountResponse[];
}

const ALL_PURPOSES: AccountPurposeKey[] = ACCOUNT_PURPOSE_OPTIONS.map((item) => item.value);

function accountOptionLabel(account: PlatformAccountResponse): string {
  const parts = [platformLabel(account.platform), `优先级 ${account.priority}`];
  if (!account.enabled) {
    parts.push('已停用');
  }
  return `${account.name}（${parts.join(' · ')}）`;
}

export function AccountSelectionFields({
  accounts
}: AccountSelectionFieldsProps): ReactElement {
  const form = Form.useFormInstance();
  const mode = Form.useWatch(['accountSelection', 'mode'], form) as
    | AccountSelectionMode
    | undefined;
  const policy = Form.useWatch(['accountSelection', 'policy'], form) as
    | 'fixed'
    | 'prefer_ordered'
    | 'round_robin'
    | undefined;
  const accountOptions = accounts.map((account) => ({
    value: account.id,
    label: accountOptionLabel(account)
  }));

  const applyModeDefaults = (nextMode: AccountSelectionMode | undefined): void => {
    if (!nextMode) {
      return;
    }
    if (nextMode === 'fixed') {
      if (!form.getFieldValue(['accountSelection', 'purposes'])) {
        form.setFieldValue(['accountSelection', 'purposes'], ALL_PURPOSES);
      }
    }
    if (nextMode === 'pool') {
      if (form.getFieldValue(['accountSelection', 'accountIds']) === undefined) {
        form.setFieldValue(['accountSelection', 'accountIds'], []);
      }
      if (form.getFieldValue(['accountSelection', 'policy']) === undefined) {
        form.setFieldValue(['accountSelection', 'policy'], 'prefer_ordered');
      }
      if (form.getFieldValue(['accountSelection', 'failover']) === undefined) {
        form.setFieldValue(['accountSelection', 'failover'], true);
      }
      if (form.getFieldValue(['accountSelection', 'maxAttempts']) === undefined) {
        form.setFieldValue(['accountSelection', 'maxAttempts'], 3);
      }
      if (form.getFieldValue(['accountSelection', 'anonymousFallback']) === undefined) {
        form.setFieldValue(['accountSelection', 'anonymousFallback'], false);
      }
      if (!form.getFieldValue(['accountSelection', 'purposes'])) {
        form.setFieldValue(['accountSelection', 'purposes'], ALL_PURPOSES);
      }
    }
  };

  return (
    <>
      <Form.Item
        name={['accountSelection', 'mode']}
        label="账号选择策略"
        extra="留空表示继承下层配置。固定账号失败后不回退；账号池支持失败切换。"
      >
        <Select
          allowClear
          placeholder="未设置（继承下层）"
          options={[...ACCOUNT_SELECTION_MODE_OPTIONS]}
          onChange={(value: AccountSelectionMode | undefined) => applyModeDefaults(value)}
        />
      </Form.Item>
      {mode === 'fixed' ? (
        <>
          <Form.Item
            name={['accountSelection', 'accountId']}
            label="固定账号"
            rules={[{ required: true, message: '请选择固定账号' }]}
          >
            <Select
              showSearch
              optionFilterProp="label"
              placeholder={accounts.length > 0 ? '选择账号' : '暂无可用账号，请先在“账号”中创建'}
              options={accountOptions}
            />
          </Form.Item>
          <Form.Item
            name={['accountSelection', 'purposes']}
            label="用途限制（可选）"
            extra="全部勾选表示使用账号默认用途；取消某项后该账号不会用于对应操作。"
          >
            <Checkbox.Group options={ACCOUNT_PURPOSE_OPTIONS} />
          </Form.Item>
        </>
      ) : null}
      {mode === 'pool' ? (
        <>
          <Form.Item
            name={['accountSelection', 'accountIds']}
            label="账号池"
            rules={[{ required: true, type: 'array', min: 1, message: '请选择至少一个账号' }]}
            extra="按选择顺序排列；留空时账号池无法保存。"
          >
            <Select
              mode="multiple"
              showSearch
              optionFilterProp="label"
              placeholder={accounts.length > 0 ? '选择多个账号' : '暂无可用账号，请先在“账号”中创建'}
              options={accountOptions}
            />
          </Form.Item>
          <Row gutter={16}>
            <Col xs={24} md={8}>
              <Form.Item
                name={['accountSelection', 'policy']}
                label="池策略"
                rules={[{ required: true, message: '请选择池策略' }]}
              >
                <Select options={[...ACCOUNT_SELECTION_POLICY_OPTIONS]} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8}>
              <Form.Item
                name={['accountSelection', 'maxAttempts']}
                label="最大尝试次数"
                extra="1–10"
                rules={[
                  {
                    type: 'number',
                    min: 1,
                    max: 10,
                    message: '请输入 1 到 10 之间的整数'
                  }
                ]}
              >
                <InputNumber min={1} max={10} precision={0} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item
                name={['accountSelection', 'failover']}
                label="失败切换"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item
                name={['accountSelection', 'anonymousFallback']}
                label="匿名回退"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
          </Row>
          <Form.Item
            name={['accountSelection', 'purposes']}
            label="用途限制（可选）"
            extra="全部勾选表示使用账号默认用途；取消某项后该账号不会用于对应操作。"
          >
            <Checkbox.Group options={ACCOUNT_PURPOSE_OPTIONS} />
          </Form.Item>
          {policy === 'fixed' ? (
            <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 12 }}>
              “固定首个”池策略仅允许选择一个账号。
            </Typography.Text>
          ) : null}
        </>
      ) : null}
    </>
  );
}
