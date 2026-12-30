import type {
  BindingRequest,
  EmployeeResponse,
  EndpointDeviceResponse,
  RoomResponse
} from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { App, Form, Modal, Radio, Select } from 'antd';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';
import { employeeOptionLabel, platformLabel } from '@/utils/endpoints';

interface BindDeviceModalProps {
  open: boolean;
  device: EndpointDeviceResponse;
  onCancel: () => void;
  onSuccess: (device: EndpointDeviceResponse) => void;
}

interface BindFormValues {
  kind: 'unbound' | 'employee' | 'room';
  employeeId?: string;
  roomId?: string;
}

function initialKind(device: EndpointDeviceResponse): BindFormValues['kind'] {
  if (device.binding.kind === 'employee' || device.binding.kind === 'room') {
    return device.binding.kind;
  }
  return 'unbound';
}

export function BindDeviceModal({
  open,
  device,
  onCancel,
  onSuccess
}: BindDeviceModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<BindFormValues>();
  const kind = Form.useWatch('kind', form);
  const [submitting, setSubmitting] = useState(false);
  const [employees, setEmployees] = useState<EmployeeResponse[]>();
  const [rooms, setRooms] = useState<RoomResponse[]>();
  const [employeesLoading, setEmployeesLoading] = useState(false);
  const [roomsLoading, setRoomsLoading] = useState(false);
  const [employeesError, setEmployeesError] = useState<string>();
  const [roomsError, setRoomsError] = useState<string>();
  const wasOpen = useRef(false);

  const loadEmployees = useCallback(async (): Promise<void> => {
    setEmployeesLoading(true);
    try {
      const response = await apiClient.employees.listEmployees({ page: 1, size: 100 });
      setEmployees(response.data.items);
      setEmployeesError(undefined);
    } catch (reason) {
      setEmployeesError(getApiErrorMessage(reason, '无法加载员工列表。'));
    } finally {
      setEmployeesLoading(false);
    }
  }, []);

  const loadRooms = useCallback(async (): Promise<void> => {
    setRoomsLoading(true);
    try {
      const response = await apiClient.rooms.listRooms({ page: 1, size: 100 });
      setRooms(response.data.items);
      setRoomsError(undefined);
    } catch (reason) {
      setRoomsError(getApiErrorMessage(reason, '无法加载直播间列表。'));
    } finally {
      setRoomsLoading(false);
    }
  }, []);

  useEffect(() => {
    if (open && !wasOpen.current) {
      form.resetFields();
      form.setFieldsValue({
        kind: initialKind(device),
        employeeId: device.binding.employee?.id,
        roomId: device.binding.room?.id
      });
    }
    wasOpen.current = open;
  }, [device, form, open]);

  useEffect(() => {
    if (!open || kind !== 'employee' || employees !== undefined || employeesError) {
      return;
    }
    void loadEmployees();
  }, [employees, employeesError, kind, loadEmployees, open]);

  useEffect(() => {
    if (!open || kind !== 'room' || rooms !== undefined || roomsError) {
      return;
    }
    void loadRooms();
  }, [kind, loadRooms, open, rooms, roomsError]);

  useErrorNotification({
    key: 'mgt-bind-device-employees-error',
    title: '员工列表加载失败',
    error: open ? employeesError : undefined,
    onRetry: () => void loadEmployees()
  });
  useErrorNotification({
    key: 'mgt-bind-device-rooms-error',
    title: '直播间列表加载失败',
    error: open ? roomsError : undefined,
    onRetry: () => void loadRooms()
  });

  const employeeOptions = useMemo(() => {
    const options = (employees ?? []).map((employee) => ({
      value: employee.id,
      label: employeeOptionLabel(employee)
    }));
    const current = device.binding.employee;
    if (current && !options.some((option) => option.value === current.id)) {
      options.unshift({
        value: current.id,
        label: employeeOptionLabel(current)
      });
    }
    return options;
  }, [device.binding.employee, employees]);

  const roomOptions = useMemo(() => {
    const options = (rooms ?? []).map((room) => ({
      value: room.id,
      label: `${room.displayName?.trim() || room.platformRoomId} · ${platformLabel(room.platform)} · ${room.platformRoomId}`
    }));
    const current = device.binding.room;
    if (current && !options.some((option) => option.value === current.id)) {
      options.unshift({
        value: current.id,
        label: `${current.displayName?.trim() || current.platformRoomId} · ${platformLabel(current.platform)} · ${current.platformRoomId}`
      });
    }
    return options;
  }, [device.binding.room, rooms]);

  const handleSubmit = async (values: BindFormValues): Promise<void> => {
    setSubmitting(true);
    try {
      const request: BindingRequest = { kind: values.kind };
      if (values.kind === 'employee') {
        request.employeeId = values.employeeId;
      }
      if (values.kind === 'room') {
        request.roomId = values.roomId;
      }
      const response = await apiClient.endpoints.bindEndpointDevice({
        id: device.id,
        bindingRequest: request
      });
      message.success('设备绑定已更新');
      onSuccess(response.data);
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '更新设备绑定失败，请稍后重试。'));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      title="绑定设备"
      okText="保存绑定"
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={() => {
        if (!submitting) {
          onCancel();
        }
      }}
      mask={{ closable: !submitting }}
      destroyOnHidden
    >
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onValuesChange={(changed: Partial<BindFormValues>) => {
          if (!changed.kind) {
            return;
          }
          if (changed.kind === 'employee') {
            form.setFieldValue('roomId', undefined);
          } else if (changed.kind === 'room') {
            form.setFieldValue('employeeId', undefined);
          } else {
            form.setFieldValue('employeeId', undefined);
            form.setFieldValue('roomId', undefined);
          }
        }}
        onFinish={(values) => void handleSubmit(values)}
      >
        <Form.Item name="kind" label="绑定类型" rules={[{ required: true, message: '请选择绑定类型' }]}>
          <Radio.Group
            options={[
              { label: '未绑定', value: 'unbound' },
              { label: '员工', value: 'employee' },
              { label: '直播间', value: 'room' }
            ]}
          />
        </Form.Item>
        {kind === 'employee' ? (
          <Form.Item
            name="employeeId"
            label="选择员工"
            rules={[{ required: true, message: '请选择员工' }]}
          >
            <Select
              showSearch
              optionFilterProp="label"
              loading={employeesLoading}
              options={employeeOptions}
              placeholder="搜索并选择员工"
            />
          </Form.Item>
        ) : null}
        {kind === 'room' ? (
          <Form.Item
            name="roomId"
            label="选择直播间"
            rules={[{ required: true, message: '请选择直播间' }]}
          >
            <Select
              showSearch
              optionFilterProp="label"
              loading={roomsLoading}
              options={roomOptions}
              placeholder="搜索并选择直播间"
            />
          </Form.Item>
        ) : null}
      </Form>
    </Modal>
  );
}
