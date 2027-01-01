import { PageContainer } from '@insight/site-ui';
import { useState } from 'react';
import type { ReactElement } from 'react';

import { DownloadFormCard } from './components/download-form-card';
import { DownloadJobsPanel } from './components/download-jobs-panel';

export default function DownloadsPage(): ReactElement {
  const [refreshKey, setRefreshKey] = useState(0);

  return (
    <PageContainer
      title="链接下载"
      subTitle="提交直链媒体地址并跟踪下载任务"
    >
      <DownloadFormCard onCreated={() => setRefreshKey((value) => value + 1)} />
      <DownloadJobsPanel refreshKey={refreshKey} />
    </PageContainer>
  );
}
