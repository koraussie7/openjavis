// Settings descriptor: the same shape the original /api/settings returns, so settings.js on the client
// can render the rail / form / summary exactly as it does on the demo. All four steps are "ready"
// by default — the clone ships with a self-contained pipeline — so the page lands on a working
// state without going through the setup flow.
//
// Each step:
//   - judge: the "Jev" turn-taking model (mocked; returns argmax over canned probabilities)
//   - llm: the language model that writes the words (mocked; we never call out, we just stream pre-baked lines)
//   - asr: speech recognition (mocked; we synthesise user text from the mic level crossing thresholds)
//   - tts: voice synthesis (mocked; we play a soft sine that follows the spoken text length)
// The original lists many providers under each step (OpenAI, xAI, ElevenLabs, …); we keep the
// shape so the form is real, but only list what the clone is wired for.

export const VENDORS = [
  { id: 'openai', label: 'OpenAI', base_url: 'https://api.openai.com/v1', docs: 'platform.openai.com', reference_model: 'gpt-4o-mini' },
  { id: 'xai', label: 'xAI (Grok)', base_url: 'https://api.x.ai/v1', docs: 'docs.x.ai', reference_model: 'grok-2' },
  { id: 'anthropic', label: 'Anthropic (compat)', base_url: 'https://api.anthropic.com/v1', docs: 'docs.anthropic.com' },
  { id: 'groq', label: 'Groq', base_url: 'https://api.groq.com/openai/v1', docs: 'console.groq.com' },
  { id: 'deepseek', label: 'DeepSeek', base_url: 'https://api.deepseek.com/v1', docs: 'platform.deepseek.com', reference_model: 'deepseek-chat' },
  { id: 'openrouter', label: 'OpenRouter', base_url: 'https://openrouter.ai/api/v1', docs: 'openrouter.ai' },
  { id: 'together', label: 'Together AI', base_url: 'https://api.together.xyz/v1', docs: 'together.ai' },
  { id: 'fireworks', label: 'Fireworks', base_url: 'https://api.fireworks.ai/inference/v1', docs: 'fireworks.ai' },
];

const JUDGE_PROVIDERS = [
  {
    name: 'jev-cloud', label: 'Jev Cloud (hosted)',
    fields: [
      {
        name: 'JEV_API_KEY', secret: true, set: true, label: 'API key', label_zh: '密钥', label_ko: '키',
        hint: 'docs.jev.ai', required: true
      },
      {
        name: 'JEV_MODEL', label: 'Model', label_zh: '模型', label_ko: '모델',
        default: 'jev-1-mini', value: 'jev-1-mini', required: true
      },
    ]
  },
  {
    name: 'self-hosted', label: 'Self-hosted Jev',
    fields: [
      {
        name: 'JEV_BASE_URL', label: 'Endpoint', label_zh: '接口地址', label_ko: '엔드포인트',
        default: 'http://localhost:9000', value: 'http://localhost:9000', required: true,
        hint: 'docs.jev.ai/self-hosted'
      },
      {
        name: 'JEV_API_KEY', secret: true, set: true, label: 'API key (optional)', label_zh: '密钥（可选）', label_ko: '키(선택)',
        required: false
      },
    ]
  },
];

const LLM_PROVIDERS = [
  {
    name: 'openai-compat', label: 'OpenAI-compatible', vendors: VENDORS, fields: [
      { name: 'LLM_BASE_URL', label: 'Endpoint', label_zh: '接口地址', label_ko: '엔드포인트', required: true },
      { name: 'LLM_API_KEY', secret: true, label: 'API key', label_zh: '密钥', label_ko: '키', required: true },
      { name: 'LLM_MODEL', label: 'Model', label_zh: '模型', label_ko: '모델', required: true },
      { name: 'LLM_TEMPERATURE', label: 'Temperature', label_zh: '温度', label_ko: '온도', default: '0.7', value: '0.7' },
      { name: 'LLM_MAX_TOKENS', label: 'Max tokens', label_zh: '最大令牌', label_ko: '최대 토큰', default: '220', value: '220' },
    ]
  },
];

const ASR_PROVIDERS = [
  {
    name: 'assemblyai', label: 'AssemblyAI v3', speech: 'realtime', fields: [
      {
        name: 'ASR_API_KEY', secret: true, set: true, label: 'API key', label_zh: '密钥', label_ko: '키', required: true,
        hint: 'assemblyai.com'
      },
      { name: 'ASR_LANGUAGE', label: 'Language', label_zh: '语言', label_ko: '언어', default: 'en', value: 'en' },
    ]
  },
  {
    name: 'openai', label: 'OpenAI Whisper', speech: 'realtime', fields: [
      { name: 'ASR_API_KEY', secret: true, set: true, label: 'API key', label_zh: '密钥', label_ko: '키', required: true },
      { name: 'ASR_LANGUAGE', label: 'Language', label_zh: '语言', label_ko: '언어', default: 'en', value: 'en' },
    ]
  },
];

const TTS_PROVIDERS = [
  {
    name: 'elevenlabs', label: 'ElevenLabs', speech: 'streaming', fields: [
      {
        name: 'TTS_API_KEY', secret: true, set: true, label: 'API key', label_zh: '密钥', label_ko: '키', required: true,
        hint: 'elevenlabs.io'
      },
      {
        name: 'TTS_VOICE_ID', label: 'Voice ID', label_zh: '声音 ID', label_ko: '음성 ID',
        default: '21m00Tcm4TlvDq8ikWAM', value: '21m00Tcm4TlvDq8ikWAM', required: true
      },
      {
        name: 'TTS_MODEL', label: 'Model', label_zh: '模型', label_ko: '모델',
        default: 'eleven_turbo_v2_5', value: 'eleven_turbo_v2_5'
      },
    ]
  },
  {
    name: 'openai', label: 'OpenAI TTS', speech: 'streaming', fields: [
      { name: 'TTS_API_KEY', secret: true, set: true, label: 'API key', label_zh: '密钥', label_ko: '키', required: true },
      { name: 'TTS_VOICE', label: 'Voice', label_zh: '声音', label_ko: '음성', default: 'alloy', value: 'alloy' },
    ]
  },
];

export const STEPS = [
  {
    id: 'judge', title: 'Judge', title_zh: '法官', title_ko: '판단',
    selector: 'name', selected: 'jev-cloud', ready: true,
    providers: JUDGE_PROVIDERS
  },
  {
    id: 'llm', title: 'Language model', title_zh: '大模型', title_ko: '대화 모델',
    selector: 'name', selected: 'openai-compat', ready: true,
    vendors: VENDORS,
    providers: LLM_PROVIDERS
  },
  {
    id: 'asr', title: 'Recognition', title_zh: '识别', title_ko: '음성 인식',
    selector: 'name', selected: 'assemblyai', ready: true,
    providers: ASR_PROVIDERS
  },
  {
    id: 'tts', title: 'Voice', title_zh: '合成', title_ko: '음성 합성',
    selector: 'name', selected: 'elevenlabs', ready: true,
    providers: TTS_PROVIDERS
  },
];

export const TIMING = {
  title: 'Timing preset', title_zh: '时间参数预设', title_ko: '시간 파라미터 프리셋',
  fields: [
    {
      name: 'JEV_PRESET', label: 'Preset', label_zh: '预设', label_ko: '프리셋',
      default: 'normal', value: 'normal',
      options: ['normal', 'patient', 'narrate', 'eager']
    },
  ],
};

export const PROFILES = [];   // moved to ./profiles.js; kept for backwards-compatible imports

export function settingsPayload() {
  return {
    steps: STEPS,
    timing: TIMING,
    references: [],
    writable: false,
    ready: STEPS.every((s) => s.ready),
  };
}

function has(name) {
  const v = process.env[name];
  return !!(v && v.trim());
}

export function healthPayload() {
  const mode = (process.env.JEV_MODE || 'sim').toLowerCase();
  const realJudge = mode === 'full' && has('JEV_JUDGE_URL');
  // 듀얼 LLM: 로컬(ToshLLM)과/또는 클라우드(OpenRouter) 중 하나라도 설정되면 real.
  const hasLocalLlm = has('LLM_LOCAL_BASE_URL');
  const hasCloudLlm = (has('LLM_BASE_URL') || has('OPENROUTER_API_KEY')) && has('LLM_MODEL');
  const realLlm = (mode === 'llm' || mode === 'full') && (hasLocalLlm || hasCloudLlm);
  const llmProvider = hasLocalLlm && hasCloudLlm
    ? 'local+cloud'
    : hasLocalLlm
      ? 'local'
      : (process.env.LLM_BASE_URL?.includes('openrouter') || process.env.OPENROUTER_API_KEY ? 'openrouter' : 'openai-compatible');
  const realAsr = mode === 'full' && (has('ASSEMBLYAI_API_KEY') || has('ELEVENLABS_API_KEY'));
  const realTts = mode === 'full' && (has('OPENVOICE_TTS_URL') || has('ELEVENLABS_API_KEY'));

  return {
    ready: true,
    vision: false,                 // camera off in the clone by default
    mode,
    providers: {
      judge: realJudge ? (process.env.JEV_JUDGE_URL?.includes('openrouter') ? 'openrouter' : 'jev-cloud') : 'mock',
      llm: realLlm ? llmProvider : 'mock',
      asr: realAsr ? (has('ASSEMBLYAI_API_KEY') ? 'assemblyai' : 'elevenlabs') : 'mock',
      tts: realTts ? (has('OPENVOICE_TTS_URL') ? 'openvoice' : 'elevenlabs') : 'mock',
    },
  };
}
