import type { RoomResponse } from '@insight/api-client';
import { Form, Modal } from 'antd';
import { useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { roomFormValues } from '../model';
import type { RoomFormValues } from '../model';
import { RoomForm } from './room-form';

export type { RoomFormValues } from '../model';

interface RoomFormModalProps {
  open: boolean;
  room?: RoomResponse;
  onCancel: () => void;
  onSubmit: (values: RoomFormValues) => Promise<void>;
}

export function RoomFormModal({ open, room, onCancel, onSubmit }: RoomFormModalProps): ReactElement {
  const [form] = Form.useForm<RoomFormValues>();
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue(roomFormValues(room));
  }, [form, open, room]);

  const handleCancel = (): void => {
    if (!submitting) {
      onCancel();
    }
  };

  const handleFinish = async (values: RoomFormValues): Promise<void> => {
    setSubmitting(true);
    try {
      await onSubmit(values);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      title={room ? '编辑直播间' : '新增直播间'}
      okText={room ? '保存修改' : '创建直播间'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={handleCancel}
      mask={{ closable: !submitting }}
      destroyOnHidden
    >
      <RoomForm form={form} room={room} disabled={submitting} onFinish={handleFinish} />
    </Modal>
  );
}
