// Pages 13 (内容库), 14 (AI 创作), 5 (知识库), 6 (媒体素材).
import { useState } from 'react';
import { useGo } from './nav';
import { Card, Icon, Note, PageTitle, Tabs } from './ui';
import { ConfirmedFaqSettings, KnowledgeImport, NarrativeLibraryPanel, StorySkillPanel, VideoLibrary } from './panels';

const MEDIA_TABS = [['video', '视频库'], ['image', '图片'], ['audio', '音频'], ['action', '预录动作']] as const;
type MediaTab = typeof MEDIA_TABS[number][0];
const MEDIA_LABELS: Record<MediaTab, string> = {video: '视频库', image: '图片', audio: '音频', action: '预录动作'};
const FAQ_NOTE = '草稿不参与自动回复；只有已发布的 FAQ 才会被直播问答检索。资料不足时不自动补写商品事实。';
const MEDIA_MISSING = '图片、音频与预录动作的引用目录尚未接入本机引擎；当前版本只提供本地视频引用目录（视频库）。';

const TITLE_CONTENT = '内容库';
const TITLE_CREATE = 'AI 创作';
const TITLE_KNOWLEDGE = '知识库';
const TITLE_MEDIA = '媒体素材';
const BACK_TO_LIBRARY = '查看内容库';

export function ContentPage() {
    return <>
        <PageTitle title={TITLE_CONTENT} />
        <div className="col"><NarrativeLibraryPanel /></div>
    </>;
}

export function CreatePage() {
    const go = useGo();
    return <>
        <PageTitle title={TITLE_CREATE} actions={
            <button onClick={() => go(13)}><Icon name="book" />{BACK_TO_LIBRARY}</button>
        } />
        <div className="col"><StorySkillPanel /></div>
    </>;
}
export function KnowledgePage() {
    return <>
        <PageTitle title={TITLE_KNOWLEDGE} />
        <div className="cols">
            <div className="col"><ConfirmedFaqSettings /></div>
            <div className="col">
                <KnowledgeImport />
                <Note>{FAQ_NOTE}</Note>
            </div>
        </div>
    </>;
}

function MediaPagePlaceholder({ label }: { label: string }) {
    return <Card title={label}>
        <Note>{MEDIA_MISSING}</Note>
    </Card>;
}

export function MediaPage() {
    const [tab, setTab] = useState<MediaTab>('video');
    return <>
        <PageTitle title={TITLE_MEDIA} />
        <Tabs label="素材类型" items={MEDIA_TABS} value={tab} onChange={setTab} />
        <div className="col" style={{marginTop: 16}}>
            {tab === 'video' ? <VideoLibrary /> : <MediaPagePlaceholder label={MEDIA_LABELS[tab]} />}
        </div>
    </>;
}

