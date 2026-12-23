import { App, Button } from 'antd';
import { useEffect, useRef } from 'react';

interface ErrorNotificationOptions {
  key: string;
  title: string;
  error: string | null | undefined;
  onRetry?: () => void;
  type?: 'error' | 'warning';
}

/** Show loading errors as a deduplicated global notification instead of an inline banner. */
export function useErrorNotification({
  key,
  title,
  error,
  onRetry,
  type = 'error'
}: ErrorNotificationOptions): void {
  const { notification } = App.useApp();
  const retryRef = useRef(onRetry);
  useEffect(() => {
    retryRef.current = onRetry;
  }, [onRetry]);
  const canRetry = Boolean(onRetry);
  useEffect(() => {
    if (!error) {
      notification.destroy(key);
      return;
    }
    notification[type]({
      key,
      title,
      description: error,
      actions: canRetry ? (
        <Button size="small" type="primary" onClick={() => retryRef.current?.()}>
          重试
        </Button>
      ) : undefined
    });
  }, [canRetry, error, key, notification, title, type]);
  useEffect(() => () => notification.destroy(key), [key, notification]);
}
