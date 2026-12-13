// Run against a local preview and an isolated `moli serve --lazy` instance
// started with --document-start-script-file test/moli-fixture.js.
import assert from 'node:assert/strict';
import {mkdir, readFile, writeFile} from 'node:fs/promises';

const base = process.env.MANAGER_TEST_URL || 'http://127.0.0.1:1421';
const endpoint = process.env.MOLI_TEST_URL || 'http://127.0.0.1:19333';
const pages = await (await fetch(`${endpoint}/json/list`)).json();
const socket = new WebSocket(pages[0].webSocketDebuggerUrl);
await new Promise((resolve,reject) => { socket.addEventListener('open',resolve,{once:true}); socket.addEventListener('error',reject,{once:true}); });
let nextId=0;
const pending=new Map();
socket.addEventListener('message',event=>{
  const message=JSON.parse(event.data);
  if (!message.id) return;
  const request=pending.get(message.id); if (!request) return;
  pending.delete(message.id); clearTimeout(request.timer);
  if (message.error) request.reject(new Error(JSON.stringify(message.error))); else request.resolve(message.result);
});
function call(method,params={}) {
  return new Promise((resolve,reject)=>{
    const id=++nextId;
    const timer=setTimeout(()=>{pending.delete(id);reject(new Error(`CDP timeout: ${method}`));},15000);
    pending.set(id,{resolve,reject,timer}); socket.send(JSON.stringify({id,method,params}));
  });
}
async function evaluate(expression) {
  const result=await call('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});
  if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
  return result.result.value;
}
async function waitFor(expression) {
  const deadline=Date.now()+15000;
  do { if (await evaluate(expression)) return; await new Promise(resolve=>setTimeout(resolve,100)); } while(Date.now()<deadline);
  throw new Error(`UI condition timed out: ${expression}; ${await evaluate('document.body.innerText')}`);
}
async function click(label,scope='document') {
  // Dispatch functional DOM clicks. Moli's on-demand geometry does not reliably
  // update scrolled coordinates; screenshot/layout inspection is separate below.
  await evaluate(`(()=>{const root=${scope};const button=[...root.querySelectorAll('button')].find(b=>b.textContent.trim()===${JSON.stringify(label)});if(!button)throw new Error('Button not found');if(button.disabled)throw new Error('Button disabled');button.click();})()`);
}
async function navigate(scenario='') {
  await call('Page.navigate',{url:`${base}/${scenario ? `?case=${scenario}` : ''}`});
  if (scenario === 'studio' || scenario === 'studio-error') await waitFor("document.querySelector('.studio-projects')!==null");
  else await waitFor("document.querySelectorAll('.card').length===2");
}
async function noErrors() { assert.deepEqual(await evaluate('window.testErrors'),[]); }

try {
  await call('Page.addScriptToEvaluateOnNewDocument',{source:await readFile(new URL('./moli-fixture.js',import.meta.url),'utf8')});
  await call('Page.enable'); await call('Runtime.enable');
  await call('Emulation.setDeviceMetricsOverride',{width:1120,height:1400,deviceScaleFactor:1,mobile:false});
  await navigate();
  if (await evaluate("document.documentElement.lang === 'en'")) {
    await evaluate("localStorage.setItem('ui-language', 'fa')");
    await navigate();
  }
  await waitFor("document.querySelectorAll('.usage-table progress').length===4");
  await waitFor("document.documentElement.lang==='fa'");
  assert.match(await evaluate("getComputedStyle(document.documentElement).fontFamily"), /Vazirmatn/);
  assert.equal(await evaluate("document.querySelector('.usage-table progress').getAttribute('value')"),'77');
  assert.equal(await evaluate('document.documentElement.dir'),'rtl');
  assert.match(await evaluate("document.querySelector('.usage-dashboard').textContent"),/هفتگی/);
  assert.match(await evaluate("document.querySelector('.usage-dashboard').textContent"),/اعتبار بازنشانی موجود\s*۲/);
  await click('مشاهدهٔ مصرف',"document.querySelectorAll('.card')[0]");
  await waitFor("document.querySelector('.reset-credit-list')?.textContent.includes('Test reset credit')");
  assert.match(await evaluate("document.querySelector('.usage-panel').textContent"), /سقف هزینهٔ فردی/);
  await evaluate("document.querySelector('.usage-detail summary').click()");
  await waitFor("document.querySelector('.usage-bucket')?.textContent.includes('Test model')");
  await click('بستن مصرف',"document.querySelectorAll('.card')[0]");
  await click('غیرفعال‌کردن حساب',"document.querySelectorAll('.card')[0]");
  await waitFor("document.querySelector('.card.selected').textContent.includes('غیرفعال در برنامه')");
  assert.equal(await evaluate("document.querySelector('.card.selected').querySelectorAll('.card-actions button:disabled').length"),3);
  assert.equal(await evaluate("document.querySelector('.usage-table tbody tr:first-child').querySelectorAll('progress').length"),0);
  await click('فعال‌سازی دوباره',"document.querySelectorAll('.card')[0]");
  await waitFor("document.querySelectorAll('.usage-table progress').length===4");
  await click('↑',"document.querySelectorAll('.usage-table tbody tr')[1]");
  await waitFor("document.querySelector('.account-table-name')?.textContent==='Test B'");
  assert.equal(await evaluate("document.querySelector('.card.selected h3').textContent"),'Test A');
  await click('↓',"document.querySelectorAll('.usage-table tbody tr')[0]");
  await waitFor("document.querySelector('.account-table-name')?.textContent==='Test A'");
  await click('تعویض حساب',"document.querySelectorAll('.card')[1]");
  await waitFor("Boolean(document.querySelector('.storage-prompt'))");
  assert.equal(await evaluate("window.testCalls.some(c=>c.command==='configure_file_storage'||c.command==='switch_profile')"),false);
  await click('انصراف');
  await waitFor("!document.querySelector('.storage-prompt')");
  assert.equal(await evaluate("window.testCalls.some(c=>c.command==='switch_profile')"),false);
  await click('تعویض حساب',"document.querySelectorAll('.card')[1]");
  await waitFor("Boolean(document.querySelector('.storage-prompt'))");
  await click('فعال‌سازی و تعویض حساب');
  await waitFor("document.querySelector('.card.selected h3')?.textContent==='Test B'");
  assert.deepEqual(await evaluate("window.testCalls.filter(c=>c.command==='configure_file_storage'||c.command==='switch_profile').map(c=>c.command)"),['configure_file_storage','switch_profile']);
  await click('باز کردن VS Code ↗',"document.querySelectorAll('.card')[1]");
  await waitFor("window.testCalls.some(c=>c.command==='open_vscode'&&c.args.id==='b')");
  await noErrors();
  console.log('PASS: all-account quotas, saved priority changes, switching, and VS Code action');
  await mkdir('target',{recursive:true});
  const screenshot=await call('Page.captureScreenshot',{format:'png'});
  await writeFile('target/moli-accounts-fa.png',Buffer.from(screenshot.data,'base64'));
  console.log('PASS: Moli layout screenshot saved');
  await call('Emulation.setDeviceMetricsOverride',{width:1120,height:1400,deviceScaleFactor:1,mobile:false});
  await navigate('provider-block');
  await waitFor("document.querySelectorAll('.quota-status.exhausted').length===1");
  assert.equal(await evaluate("document.querySelector('.quota-status.exhausted').closest('tr').querySelector('.account-table-name').textContent"),'Test A');
  await navigate('usage-error');
  await waitFor("document.querySelectorAll('.quota-status.unknown').length===2");
  assert.equal(await evaluate("document.querySelectorAll('.usage-table progress').length"),0);
  assert.equal(await evaluate("document.querySelectorAll('.usage-table tbody tr')[1].querySelectorAll('td:last-child button').length"),0);
  await click('تلاش برای تمدید نشست در VS Code',"document.querySelectorAll('.usage-table tbody tr')[0]");
  await waitFor("window.testCalls.some(c=>c.command==='open_vscode'&&c.args.id==='a')&&!document.querySelector('main').matches('[aria-busy=true]')");
  assert.equal(await evaluate("window.testCalls.some(c=>c.command==='begin_profile_login')"),false);
  await click('ورود مجدد به این حساب',"document.querySelectorAll('.usage-table tbody tr')[0]");
  await waitFor("Boolean(document.querySelector('.login-state'))");
  await click('تأیید ورود');
  await waitFor("!document.querySelector('.login-state')");
  await noErrors();
  console.log('PASS: unavailable quota never appears as zero consumption');
  await navigate('wrong-profile');
  await waitFor("document.querySelectorAll('.quota-status.unknown').length===2");
  assert.equal(await evaluate("document.querySelectorAll('.usage-table progress').length"),0);
  await noErrors();
  console.log('PASS: another account quota is rejected');
  await navigate('restricted-region');
  await waitFor("document.querySelector('.usage-dashboard [role=status]')?.textContent.includes('زمان بررسی بعدی')");
  assert.equal(await evaluate("document.querySelector('.usage-dashboard .usage-heading button').disabled"), true);
  await evaluate("document.querySelectorAll('nav button')[2].click()");
  await waitFor("Boolean(document.querySelector('.recovery-actions'))");
  await click('باز کردن پوشهٔ گزارش‌ها');
  await waitFor("window.testCalls.some(call=>call.command==='open_logs')");
  await noErrors();
  console.log('PASS: regional pause and access to daily logs');
  await navigate();
  await evaluate("document.querySelectorAll('nav button')[1].click()");
  await waitFor("Boolean(document.querySelector('.automation-settings'))");
  await evaluate("document.querySelectorAll('.automation-settings input[type=checkbox]')[0].click()");
  await evaluate("document.querySelectorAll('.automation-settings input[type=checkbox]')[2].click()");
  await evaluate(`(()=>{const inputs=document.querySelectorAll('.sms-fields input');const set=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set;for(const [i,value] of ['TEST_ONLY_SMS_KEY','+983000505','+989120000000'].entries()){set.call(inputs[i],value);inputs[i].dispatchEvent(new Event('input',{bubbles:true}));}})()`);
  await click('ذخیرهٔ تنظیمات اعلان');
  await waitFor("window.testCalls.some(c=>c.command==='save_settings'&&c.args.settings.quotaAlertsEnabled&&c.args.settings.smsEnabled&&c.args.smsApiKey==='TEST_ONLY_SMS_KEY')");
  await waitFor("document.querySelector('.sms-fields input[type=password]')?.value===''");
  await click('ارسال پیامک آزمایشی با تنظیمات ذخیره‌شده');
  await waitFor("window.testCalls.some(c=>c.command==='send_test_sms')");
  await click('آزمایش اعلان ویندوز');
  await waitFor("window.testCalls.some(c=>c.command==='test_notification')");
  await evaluate("window.testEmit('usage-alert',{profileName:'Test A',kind:'quota-exhausted',createdAt:Math.floor(Date.now()/1000),smsStatus:'failed',notificationStatus:'sent'})");
  await waitFor("document.querySelector('main > .alert.error[role=status]')?.textContent.includes('سهمیهٔ حساب «Test A» تمام شد')&&document.body.textContent.includes('ارسال پیامک انجام نشد')");
  assert.equal(await evaluate("window.testCalls.some(call=>call.command==='switch_profile')"),false);
  await noErrors();
  console.log('PASS: automation settings, secret input clearing, SMS/notification tests, and failed SMS status');
  await evaluate(`(()=>{const select=document.querySelector('select');Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(select,'en');select.dispatchEvent(new Event('change',{bubbles:true}));document.querySelector('nav button').click();})()`);
  await waitFor("document.documentElement.dir==='ltr'&&document.querySelector('h1')?.textContent.length>0");
  await waitFor("document.querySelector('main > .alert.error[role=status]')?.textContent.includes('The quota for Test A has run out')");
  assert.match(await evaluate("document.querySelector('.usage-table').textContent"),/remaining/);
  await noErrors();
  console.log('PASS: English labels and LTR dashboard');
  assert.equal(await evaluate("document.querySelectorAll('nav button').length"),3);
  await navigate('studio');
  await waitFor("document.querySelectorAll('nav button').length===4");
  assert.equal(await evaluate("document.querySelector('.app-navigation button[aria-current=page]')?.textContent.includes('Workspace')"),true);
  await waitFor("document.querySelector('h1')?.textContent==='Workspace'");
  await waitFor("document.querySelector('.studio-project-list')?.textContent.includes('پروژهٔ فارسی')");
  await click('Choose a project folder');
  await waitFor("document.querySelector('.studio-project-detail')?.textContent.includes('Release notes')");
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='choose_studio_project').args"), {language:'en'});
  await click('Choose a project folder');
  await waitFor("window.testCalls.filter(call=>call.command==='choose_studio_project').length===2&&!document.querySelector('.studio-project-heading button').disabled");
  assert.match(await evaluate("document.querySelector('.studio-project-detail').textContent"), /Release notes/);
  await evaluate("document.querySelector('.studio-project-recents summary').click();document.querySelector('.studio-project-list li:last-child button').click()");
  await waitFor("document.querySelector('.studio-project-detail')?.textContent.includes('feature/studio')");
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='open_studio_project').args"), {id:'project-a'});
  assert.equal(await evaluate("document.querySelectorAll('.studio-project-heading option').length"), 2);
  await evaluate("(()=>{const select=document.querySelector('.studio-project-heading select');select.value='project-b';select.dispatchEvent(new Event('change',{bubbles:true}));})()");
  await waitFor("document.querySelector('.studio-project-detail')?.textContent.includes('No Git repository found.')");
  assert.equal(await evaluate("window.testCalls.some(call=>call.command==='search_studio_project')"),false);
  await evaluate("document.querySelector('.studio-project-tools summary').click()");
  const searchScope = "document.querySelector('.studio-project-search')";
  await evaluate(`${searchScope}.querySelector('summary').click()`);
  await evaluate(`(()=>{const root=${searchScope};const select=root.querySelector('select');select.value='path';select.dispatchEvent(new Event('change',{bubbles:true}));const input=root.querySelector('input[type=search]');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,'release');input.dispatchEvent(new Event('input',{bubbles:true}));})()`);
  await click('Search files', searchScope);
  await waitFor(`${searchScope}.querySelector('.studio-search-results')?.textContent.includes('release.txt')`);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='search_studio_project').args"),
    {projectId:'project-b',query:{term:'release',mode:'path',matchCase:false,exclude:[]}});
  await click('Close active project', "document.querySelector('.studio-project-actions')");
  await waitFor("document.querySelector('.studio-project-detail')?.textContent.includes('feature/studio')");
  assert.equal(await evaluate(`${searchScope}.querySelector('.studio-search-results')===null`),true);
  console.log('PASS: choose and reopen local projects, cancellation, Git metadata and open-project switching');
  const gitScope = "document.querySelector('.studio-git-review')";
  await click('Show changes', gitScope);
  await waitFor(`${gitScope}.querySelectorAll('li').length===3`);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='list_studio_project_changes').args"), {projectId:'project-a'});
  const stagedFile = `[...${gitScope}.querySelectorAll('li button')][0]`;
  await evaluate(`${stagedFile}.click()`);
  await waitFor(`${gitScope}.querySelector('.studio-git-patch pre')?.textContent.includes('Staged <script>')`);
  assert.equal(await evaluate(`${gitScope}.querySelector('.studio-git-patch script')===null`),true);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='read_studio_project_patch').args"), {projectId:'project-a',changeId:'fixture-staged'});
  await evaluate(`${gitScope}.querySelectorAll('li button')[2].click()`);
  await waitFor(`${gitScope}.querySelector('.studio-git-patch')?.textContent.includes('Preview hidden for protected content.')`);
  assert.equal(await evaluate(`${gitScope}.querySelector('.studio-git-patch pre')===null`),true);
  await click('Refresh changes', gitScope);
  await waitFor(`${gitScope}.querySelector('.studio-git-patch')===null && ${gitScope}.querySelectorAll('li').length===3`);
  console.log('PASS: scoped Git review, safe patch display, protected-file preview and refresh');
  await evaluate(`${searchScope}.querySelector('summary').click()`);
  await evaluate(`(()=>{const root=${searchScope};const input=root.querySelector('input[type=search]');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,'needle');input.dispatchEvent(new Event('input',{bubbles:true}));root.querySelector('input[type=checkbox]').click();root.querySelector('form details summary').click();const excluded=root.querySelector('textarea');Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(excluded,'ignored');excluded.dispatchEvent(new Event('input',{bubbles:true}));})()`);
  await click('Search files', searchScope);
  await waitFor(`${searchScope}.querySelector('.studio-search-lines pre')?.textContent.includes('needle <b>safe</b>')`);
  assert.equal(await evaluate(`${searchScope}.querySelector('.studio-search-lines b')===null`),true);
  await evaluate(`${searchScope}.querySelector('.studio-search-results summary').click()`);
  await waitFor(`${searchScope}.querySelector('.studio-search-results details')?.open`);
  assert.equal(await evaluate(`${searchScope}.querySelector('.studio-search-metadata').textContent.includes('SHA-256')`),true);
  assert.deepEqual(await evaluate("window.testCalls.filter(call=>call.command==='search_studio_project').at(-1).args"),
    {projectId:'project-a',query:{term:'needle',mode:'text',matchCase:true,exclude:['ignored']}});
  console.log('PASS: local file and content search, Git labels, exclusions, safe excerpts and project isolation');
  const studioScope = "document.querySelector('.studio-session-scope')";
  async function selectStudioAccount(id) {
    await evaluate(`(()=>{const select=${studioScope}.querySelector('select');select.value=${JSON.stringify(id)};select.dispatchEvent(new Event('change',{bubbles:true}));})()`);
  }
  await waitFor(`${studioScope}.querySelector('select')!==null`);
  assert.equal(await evaluate("window.testCalls.some(call=>call.command==='studio_scope_status')"), false);
  await selectStudioAccount('b');
  await waitFor(`${studioScope}.textContent.includes('Authorize this account')`);
  assert.equal(await evaluate("window.testCalls.some(call=>call.command==='authorize_studio_scope')"), false);
  await click('Authorize account for project', studioScope);
  await waitFor(`${studioScope}.textContent.includes('Sign in once')`);
  // Reopen the project before login: authorization persists the binding, but
  // never skips login or selects another identity.
  await click('Close active project', "document.querySelector('.studio-project-actions')");
  await evaluate("(()=>{const list=document.querySelector('.studio-project-recents');list.open=true;[...list.querySelectorAll('.studio-project-list button')].find(button=>button.textContent.includes('پروژهٔ فارسی')).click();})()");
  await waitFor(`${studioScope}.querySelector('select')?.value==='b' && ${studioScope}.textContent.includes('Sign in once')`);
  assert.equal(await evaluate("window.testCalls.filter(call=>call.command==='authorize_studio_scope').length"),1);
  await click('Sign in with Codex', studioScope);
  await waitFor(`${studioScope}.textContent.includes('Finish signing in')`);
  await evaluate("window.completeStudioLogin('b',false)");
  await click('Check sign-in status', studioScope);
  await waitFor(`${studioScope}.textContent.includes('differs from your selection')`);
  assert.equal(await evaluate(`${studioScope}.textContent.includes('Read project sessions')`), false);
  await click('Sign in with Codex', studioScope);
  await waitFor(`${studioScope}.textContent.includes('Finish signing in')`);
  await evaluate("window.completeStudioLogin('b',true)");
  await click('Check sign-in status', studioScope);
  await waitFor(`${studioScope}.textContent.includes('ready to read')`);
  await waitFor(`${studioScope}.querySelector('.studio-session-list')?.textContent.includes('Saved project discussion')`);
  assert.equal(await evaluate("window.testCalls.filter(call=>call.command==='list_studio_threads').length"),1);
  assert.equal(await evaluate("window.testCalls.some(call=>call.command==='start_studio_chat')"),false);
  assert.equal(await evaluate(`${studioScope}.querySelector('.studio-account-settings').open`),false);
  await waitFor(`${studioScope}.querySelector('.studio-recovery-list')?.querySelectorAll('li').length===2`);
  assert.equal(await evaluate(`${studioScope}.textContent.includes('Studio never retries automatically.')`),true);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='list_studio_recoveries').args"),
    {projectId:'project-a',profileId:'b'});
  await click('Open conversation for review', studioScope);
  await waitFor("window.testCalls.some(call=>call.command==='read_studio_chat' && call.args.threadId==='interrupted-thread-1')");
  await waitFor(`${studioScope}.querySelector('.studio-chat-transcript')?.textContent.includes('Interrupted request for review (synthetic fixture)')`);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='studio_thread_history' && call.args.threadId==='interrupted-thread-1').args"),
    {projectId:'project-a',profileId:'b',threadId:'interrupted-thread-1',cursor:null});
  assert.equal(await evaluate(`${studioScope}.querySelector('.studio-history .usage-error')===null`),true);
  assert.equal(await evaluate(`${studioScope}.querySelectorAll('.studio-conversation-nav [data-conversation-select]').length>0`),true);
  await click('Reviewed; dismiss warning', studioScope);
  await waitFor(`${studioScope}.querySelector('.studio-recovery-list')?.querySelectorAll('li').length===1`);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='mark_studio_recovery_reviewed').args"),
    {projectId:'project-a',profileId:'b',intentId:'interrupted-1'});
  await click('Reviewed; dismiss warning', studioScope);
  await waitFor(`${studioScope}.querySelector('.studio-recovery-alert')===null`);
  assert.equal(await evaluate("window.testCalls.some(call=>call.command==='start_studio_chat')"),false);
  console.log('PASS: scoped unfinished-turn recovery, transcript review, explicit dismissal, and no automatic retry');
  assert.equal(await evaluate("window.testCalls.some(call=>call.command==='inspect_studio_configuration')"),false);
  await evaluate(`${studioScope}.querySelector('.studio-sidebar-extra summary').click()`);
  await click('Codex compatibility', studioScope);
  await waitFor("document.querySelector('.studio-compat-summary')?.textContent.includes('Update required')");
  await evaluate("document.querySelectorAll('.studio-compatibility summary').forEach(item=>item.click())");
  await waitFor("[...document.querySelectorAll('.studio-compatibility details')].every(item=>item.open)");
  assert.equal(await evaluate("document.querySelector('.studio-compatibility').textContent.includes('Project · Disabled')"),true);
  assert.equal(await evaluate("document.querySelector('.studio-compatibility').textContent.includes('TEAM_GUIDE.md') && document.querySelector('.studio-compatibility').textContent.includes('fixture-mcp')"),true);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='inspect_studio_configuration').args"), {projectId:'project-a',profileId:'b'});
  await click('Codex compatibility', studioScope);
  console.log('PASS: explicit scope-bound configuration report, policy provenance, Rules, and unconfigured sandbox status');
  await waitFor(`${studioScope}.querySelector('.studio-session-list')?.textContent.includes('Saved project discussion')`);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='list_studio_threads').args"),
    {projectId:'project-a',profileId:'b',cursor:null,searchTerm:null});
  await click('More conversations', studioScope);
  await waitFor(`${studioScope}.querySelector('.studio-session-list')?.textContent.includes('Another saved discussion')`);
  assert.deepEqual(await evaluate("window.testCalls.filter(call=>call.command==='list_studio_threads')[1].args"),
    {projectId:'project-a',profileId:'b',cursor:'fixture-next',searchTerm:null});
  await evaluate(`${studioScope}.querySelector('.studio-native-history summary').click()`);
  await click('Read Codex chats', studioScope);
  await waitFor(`${studioScope}.querySelector('.studio-native-history .studio-session-list')?.textContent.includes('Codex app discussion')`);
  assert.equal(await evaluate(`${studioScope}.querySelector('.studio-native-history').textContent.includes('Older chats or chats without this ID may still appear.')`),true);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='list_codex_threads').args"),
    {projectId:'project-a',profileId:'b',cursor:null,searchTerm:null});
  await click('Codex app discussion', `${studioScope}.querySelector('.studio-native-history')`);
  await waitFor(`${studioScope}.querySelector('.studio-native-history .studio-chat-transcript')?.textContent.includes('Saved Codex answer')`);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='read_codex_thread_history').args"),
    {projectId:'project-a',profileId:'b',threadId:'native-fixture-thread',cursor:null});
  const nativeChatShot=await call('Page.captureScreenshot',{format:'png'});
  await writeFile('target/moli-studio-native-chat-en.png',Buffer.from(nativeChatShot.data,'base64'));
  await click('Codex app follow-up', `${studioScope}.querySelector('.studio-native-history')`);
  await waitFor(`${studioScope}.querySelector('.studio-native-history .studio-chat-transcript')?.textContent.includes('Second Codex answer')`);
  assert.deepEqual(await evaluate("window.testCalls.filter(call=>call.command==='read_codex_thread_history')[1].args"),
    {projectId:'project-a',profileId:'b',threadId:'native-fixture-thread-2',cursor:null});
  await evaluate(`(()=>{const button=[...document.querySelectorAll('.studio-conversation-nav [data-conversation-select]')].find(item=>item.getAttribute('aria-label')?.endsWith('Codex app discussion'));if(!button)throw new Error('First Codex conversation tab not found');button.click();})()`);
  await waitFor(`${studioScope}.querySelector('.studio-native-history .studio-chat-transcript')?.textContent.includes('Saved Codex answer')`);
  assert.equal(await evaluate(`${studioScope}.querySelector('.studio-native-history').open`),true);
  await evaluate(`(()=>{const button=[...document.querySelectorAll('.studio-conversation-nav [data-conversation-select]')].find(item=>{
    const label=item.getAttribute('aria-label')||'';
    return label.startsWith('Studio conversation: ') || label.startsWith('گفت‌وگوی Studio: ');
  });if(!button)throw new Error('New Studio conversation tab not found');button.click();})()`);
  await waitFor(`${studioScope}.querySelector('.studio-chat #studio-prompt')!==null`);
  assert.equal(await evaluate(`${studioScope}.querySelector('.studio-native-history').open`),false);
  assert.equal(await evaluate(`${studioScope}.querySelector('.studio-shortcut-help')?.textContent.includes('Ctrl+PageUp')`),true);
  const selectedTabBeforeShortcut = await evaluate("document.querySelector('.studio-conversation-nav [data-conversation-select][aria-current=page]')?.getAttribute('aria-label')");
  await evaluate("document.dispatchEvent(new KeyboardEvent('keydown',{key:'PageDown',ctrlKey:true,bubbles:true,cancelable:true}))");
  await waitFor(`document.querySelector('.studio-conversation-nav [data-conversation-select][aria-current=page]')?.getAttribute('aria-label')!==${JSON.stringify(selectedTabBeforeShortcut)}`);
  await evaluate("document.dispatchEvent(new KeyboardEvent('keydown',{key:'PageUp',ctrlKey:true,bubbles:true,cancelable:true}))");
  await waitFor(`document.querySelector('.studio-conversation-nav [data-conversation-select][aria-current=page]')?.getAttribute('aria-label')===${JSON.stringify(selectedTabBeforeShortcut)}`);
  const inputTabBeforeShortcut = await evaluate("(()=>{const textarea=document.querySelector('#studio-prompt');textarea.focus();return document.querySelector('.studio-conversation-nav [data-conversation-select][aria-current=page]')?.getAttribute('aria-label')})()");
  await evaluate("document.querySelector('#studio-prompt').dispatchEvent(new KeyboardEvent('keydown',{key:'PageDown',ctrlKey:true,bubbles:true,cancelable:true}))");
  assert.equal(await evaluate("document.querySelector('.studio-conversation-nav [data-conversation-select][aria-current=page]')?.getAttribute('aria-label')"),inputTabBeforeShortcut);
  console.log('PASS: Ctrl+PageUp/PageDown switches conversation tabs and leaves the composer untouched');
  await evaluate(`(()=>{const select=[...document.querySelectorAll('select')].find(item=>[...item.options].some(option=>option.value==='fa')&&[...item.options].some(option=>option.value==='en'));if(!select)throw new Error('Language selector not found');Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(select,'fa');select.dispatchEvent(new Event('change',{bubbles:true}));})()`);
  await waitFor("document.documentElement.lang==='fa'&&document.documentElement.dir==='rtl'");
  assert.equal(await evaluate("document.querySelector('.studio-conversation-nav [data-conversation-select][aria-current=page]')?.getAttribute('aria-label')?.startsWith('گفت‌وگوی Studio: ')"),true);
  await evaluate(`(()=>{const button=[...document.querySelectorAll('.studio-conversation-nav [data-conversation-select]')].find(item=>item.getAttribute('aria-label')?.endsWith('Codex app discussion'));if(!button)throw new Error('Codex history tab not found');button.click();})()`);
  await waitFor(`${studioScope}.querySelector('.studio-native-history .studio-chat-transcript')?.textContent.includes('Saved Codex answer')`);
  assert.equal(await evaluate(`${studioScope}.querySelector('.studio-native-history').textContent.includes('چت‌های قدیمی یا بدون این شناسه نیز ممکن است نمایش داده شوند.')`),true);
  await evaluate(`(()=>{const button=[...document.querySelectorAll('.studio-conversation-nav [data-conversation-select]')].find(item=>item.getAttribute('aria-label')?.startsWith('گفت‌وگوی Studio: '));if(!button)throw new Error('Studio conversation tab not found');button.click();})()`);
  await waitFor(`${studioScope}.querySelector('.studio-chat #studio-prompt')!==null`);
  await evaluate(`(()=>{const select=[...document.querySelectorAll('select')].find(item=>[...item.options].some(option=>option.value==='fa')&&[...item.options].some(option=>option.value==='en'));Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(select,'en');select.dispatchEvent(new Event('change',{bubbles:true}));})()`);
  await waitFor("document.documentElement.lang==='en'&&document.documentElement.dir==='ltr'");
  assert.equal(await evaluate("document.querySelector('.studio-conversation-nav [data-conversation-select][aria-current=page]')?.getAttribute('aria-label')?.startsWith('Studio conversation: ')"),true);
  console.log('PASS: list Codex chats and switch between native and Studio conversation tabs');
  const prompt = 'این فایل را توضیح بده';
  await waitFor("document.querySelector('#studio-prompt')?.disabled===false");
  await click('Studio token report', "document.querySelector('.studio-chat')");
  await waitFor("document.querySelector('.studio-token-table tbody')?.textContent.includes('openai/fixture-model')");
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='read_studio_token_ledger').args"),
    {projectId:'project-a',profileId:'b',threadId:null});
  await click('Studio token report', "document.querySelector('.studio-chat')");
  await evaluate(`(()=>{const input=document.querySelector('#studio-prompt');Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(input,${JSON.stringify(prompt)});input.dispatchEvent(new Event('input',{bubbles:true}));})()`);
  const draftScope = "document.querySelector('.studio-composer')";
  await click('Add attachments', draftScope);
  await waitFor("document.querySelector('.studio-attachments')?.textContent.includes('Note <b>safe</b>')");
  assert.equal(await evaluate("document.querySelector('.studio-attachments b')===null"),true);
  await evaluate(`(()=>{
    const event=new Event('paste',{bubbles:true,cancelable:true});
    const bytes=Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAAD0lEQVR4AQEEAPv/ABmVfwH4AS4XjgtWAAAAAElFTkSuQmCC'),ch=>ch.charCodeAt(0));
    Object.defineProperty(event,'clipboardData',{value:{files:[new File([bytes],'screenshot.png',{type:'image/png'})]}});
    document.querySelector('#studio-prompt').dispatchEvent(event);
  })()`);
  await waitFor("document.querySelector('.studio-attachments img')?.alt==='Attachment image preview'");
  await evaluate(`(()=>{
    const event=new Event('drop',{bubbles:true,cancelable:true});
    Object.defineProperty(event,'dataTransfer',{value:{files:[new File(['test'],'drop.txt',{type:'text/plain'})]}});
    document.querySelector('.studio-composer').dispatchEvent(event);
  })()`);
  await waitFor("document.querySelector('.studio-attachments')?.textContent.includes('drop.txt')");
  await evaluate("document.querySelector('button[aria-label=\"Remove attachment drop.txt\"]').click()");
  await waitFor("document.querySelectorAll('.studio-attachments li').length===2");
  await waitFor("window.testCalls.some(call=>call.command==='save_studio_draft') && Array.from(document.querySelectorAll('.studio-session-scope button')).some(button=>button.textContent==='New conversation'&&!button.disabled)");
  await click('New conversation', studioScope);
  await waitFor("document.querySelector('#studio-prompt')?.value==='این فایل را توضیح بده' && document.querySelectorAll('.studio-attachments li').length===2");
  assert.equal(await evaluate("document.querySelector('.studio-chat button[type=submit]').disabled"),true);
  await evaluate("document.querySelector('.studio-attachment-consent input').click()");
  await waitFor("document.querySelector('.studio-chat button[type=submit]')?.disabled===false");
  await click('Start a new conversation', "document.querySelector('.studio-chat')");
  await waitFor("document.querySelector('.studio-chat .studio-chat-transcript')?.textContent.includes('این فایل را توضیح بده')");
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='start_studio_chat').args"),
    {projectId:'project-a',profileId:'b',threadId:null,prompt,options:{attachmentIds:['attachment-1','attachment-2'],shareExternal:true,
      reviewChanges:false,skillIds:[],shareExternalSkills:false,tokenBudget:null,retainCommandLogs:false}});
  console.log('PASS: picker, clipboard, file drop, preview, removal, draft restoration and explicit attachment consent');
  await evaluate("window.streamStudioChat('پاسخ Codex <b>safe</b>')");
  await waitFor("document.querySelector('.studio-chat .studio-chat-transcript')?.textContent.includes('پاسخ Codex <b>safe</b>')");
  await waitFor("document.querySelector('#studio-prompt')?.disabled===false");
  assert.equal(await evaluate("document.querySelector('.studio-composer button[type=submit]').disabled"),true);
  const nextDraft = 'Prepare follow-up while the response runs';
  await evaluate(`(()=>{const input=document.querySelector('#studio-prompt');Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(input,${JSON.stringify(nextDraft)});input.dispatchEvent(new Event('input',{bubbles:true}));})()`);
  await waitFor(`window.testCalls.some(call=>call.command==='save_studio_draft' && call.args.prompt===${JSON.stringify(nextDraft)})`);
  assert.equal(await evaluate("window.testCalls.filter(call=>call.command==='start_studio_chat').length"),1);
  await evaluate("window.streamStudioMcp('failed',true)");
  await waitFor("document.querySelector('.studio-mcp-startup')?.textContent.includes('MCP sign-in required')");
  await evaluate("window.streamStudioCommand('inProgress','live <b>safe</b>')");
  await waitFor("document.querySelector('.studio-commands summary')?.textContent.includes('Running')");
  await evaluate("document.querySelector('.studio-commands summary').click()");
  await waitFor("document.querySelector('.studio-commands details')?.open");
  assert.equal(await evaluate("document.querySelector('.studio-commands pre').textContent"), 'live <b>safe</b>');
  assert.equal(await evaluate("document.querySelector('.studio-commands pre b') !== null"), false);
  assert.equal(await evaluate("document.querySelector('.studio-test-results')===null"),true);
  await evaluate("window.streamStudioCommand('failed','one merged stream',7,{summaries:{rust:{reports:2,counts:{passed:4,failed:1,skipped:2}}},details:['test parser::<b>invalid</b> ... FAILED'],detailsLimited:true})");
  await waitFor("document.querySelector('.studio-commands details[open]')?.textContent.includes('Exit code 7')");
  assert.equal(await evaluate("document.querySelector('.studio-commands summary').textContent.includes('Failed')"), true);
  assert.equal(await evaluate("document.querySelector('.studio-commands details').textContent.includes('sensitive information')"), true);
  await waitFor("document.querySelector('.studio-test-results')?.textContent.includes('Reported test results')");
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.studio-test-results dl > div')].map(row=>[row.querySelector('dt').textContent,row.querySelector('dd').textContent])"),
    [['Passed','4'],['Failed','1'],['Skipped','2']]);
  await evaluate("document.querySelector('.studio-test-results summary').click()");
  await waitFor("document.querySelector('.studio-test-results details')?.open");
  assert.equal(await evaluate("document.querySelector('.studio-test-results code').textContent"),'test parser::<b>invalid</b> ... FAILED');
  assert.equal(await evaluate("document.querySelector('.studio-test-results code b')===null"),true);
  assert.equal(await evaluate("document.querySelector('.studio-test-results .hint').textContent.includes('only some failure details')"),true);
  console.log('PASS: live command output, native exit status, structured test counts and safe failure details');
  assert.equal(await evaluate("document.querySelector('.studio-chat .studio-chat-transcript b')===null"),true);
  await click('Saved project discussion', studioScope);
  await waitFor("document.querySelector('.studio-chat .studio-chat-transcript')?.textContent.includes('پاسخ ذخیره‌شده <b>safe</b>')");
  await waitFor(`${studioScope}.textContent.includes('A response is running in another conversation.')`);
  assert.equal(await evaluate("[...document.querySelectorAll('.studio-conversation-nav [data-conversation-select]')].some(button=>button.textContent.includes('Codex'))"),true);
  assert.equal(await evaluate("[...document.querySelectorAll('.studio-conversation-nav [data-conversation-select]')].filter(button=>button.textContent.includes('Codex')).every(button=>button.disabled)"),true);
  const activeRunShortcutSetup = await evaluate(`(()=>{const tabs=[...document.querySelectorAll('.studio-conversation-nav [data-conversation-select]')];const startIndex=tabs.findIndex((tab,index)=>tab.getAttribute('aria-label')?.startsWith('Studio conversation: ')&&tabs[index+1]?.textContent.includes('Codex'));if(startIndex<0)return null;const studioTabs=tabs.filter(tab=>tab.getAttribute('aria-label')?.startsWith('Studio conversation: ')).map(tab=>tab.getAttribute('aria-label'));const startLabel=tabs[startIndex].getAttribute('aria-label');const startStudioIndex=studioTabs.indexOf(startLabel);tabs[startIndex].click();return {startLabel,expectedNext:studioTabs[(startStudioIndex+1)%studioTabs.length],studioCount:studioTabs.length}})()`);
  assert.ok(activeRunShortcutSetup);
  assert.ok(activeRunShortcutSetup.studioCount>=2);
  assert.notEqual(activeRunShortcutSetup.startLabel,activeRunShortcutSetup.expectedNext);
  await waitFor(`document.querySelector('.studio-conversation-nav [data-conversation-select][aria-current=page]')?.getAttribute('aria-label')===${JSON.stringify(activeRunShortcutSetup.startLabel)}`);
  await evaluate("document.dispatchEvent(new KeyboardEvent('keydown',{key:'PageDown',ctrlKey:true,bubbles:true,cancelable:true}))");
  await waitFor(`document.querySelector('.studio-conversation-nav [data-conversation-select][aria-current=page]')?.getAttribute('aria-label')===${JSON.stringify(activeRunShortcutSetup.expectedNext)}`);
  if (!await evaluate("[...document.querySelectorAll('.studio-chat button')].some(button=>button.textContent.includes('Stop response'))")) {
    await click('Return to running conversation', studioScope);
  }
  await waitFor("Array.from(document.querySelectorAll('.studio-chat button')).some(button=>button.textContent.includes('Stop response'))");
  await waitFor(`document.querySelector('#studio-prompt')?.value===${JSON.stringify(nextDraft)}`);
  console.log('PASS: switch to saved chat and return while a response keeps running; next draft retained');
  await click('Close active project', "document.querySelector('.studio-project-actions')");
  await evaluate("(()=>{const list=document.querySelector('.studio-project-recents');list.open=true;[...list.querySelectorAll('.studio-project-list button')].find(button=>button.textContent.includes('پروژهٔ فارسی')).click();})()");
  await waitFor(`document.querySelector('.studio-chat .studio-chat-transcript')?.textContent.includes('پاسخ Codex <b>safe</b>') && document.querySelector('#studio-prompt')?.value===${JSON.stringify(nextDraft)}`);
  assert.equal(await evaluate("window.testCalls.filter(call=>call.command==='start_studio_chat').length"),1);
  await waitFor("window.testCalls.some(call=>call.command==='read_studio_chat' && call.args.knownId==='1')");
  console.log('PASS: reopening project reattaches to active run without redispatch');
  await click('Stop response', "document.querySelector('.studio-chat')");
  await waitFor("document.querySelector('.studio-chat')?.textContent.includes('Stopping Codex')");
  await evaluate("window.streamStudioChat('پاسخ متوقف شد', 'interrupted')");
  await waitFor("[...document.querySelectorAll('.studio-chat [role=status]')].some(item=>item.textContent.includes('Response stopped.'))");
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='stop_studio_chat').args"), {projectId:'project-a',profileId:'b',id:'1'});
  console.log('PASS: scoped composer, safe text streaming, and stopping through Workspace');
  await waitFor("document.querySelector('.studio-session-list button')?.disabled===false");
  await click('Saved project discussion', studioScope);
  await waitFor("document.querySelector('.studio-chat .studio-chat-transcript')?.textContent.includes('پاسخ ذخیره‌شده <b>safe</b>')");
  assert.equal(await evaluate("document.querySelector('.studio-chat .studio-chat-transcript b')===null"),true);
  const chatScope = "document.querySelector('.studio-chat')";
  await click('Older messages', chatScope);
  await waitFor("document.querySelector('.studio-chat .studio-chat-transcript')?.textContent.includes('پیام قدیمی‌تر')");
  await click('Newest messages', chatScope);
  await waitFor("document.querySelector('.studio-chat .studio-chat-transcript')?.textContent.includes('پرسش ذخیره‌شده')");
  const followup = 'این دلیل را بیشتر توضیح بده';
  await waitFor("document.querySelector('#studio-prompt')?.disabled===false");
  await evaluate(`(()=>{const input=document.querySelector('#studio-prompt');Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(input,${JSON.stringify(followup)});input.dispatchEvent(new Event('input',{bubbles:true}));})()`);
  await waitFor("document.querySelector('.studio-chat button[type=submit]')?.disabled===false");
  await evaluate("document.querySelector('.studio-composer-options summary').click()");
  await evaluate("document.querySelector('.studio-chat input[type=checkbox]').click()");
  await click('Codex skills', chatScope);
  await waitFor("document.querySelectorAll('.studio-skill-list li').length===3");
  assert.equal(await evaluate("document.querySelector('.studio-skill-description b') !== null"), false);
  assert.equal(await evaluate("document.querySelectorAll('.studio-skill-list input')[2].disabled"), true);
  await evaluate(`(()=>{const input=document.querySelector('.studio-skill-options > label input');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,'$home-fixture');input.dispatchEvent(new Event('input',{bubbles:true}));})()`);
  await waitFor("document.querySelectorAll('.studio-skill-list li').length===1");
  await evaluate("document.querySelector('.studio-skill-list input').click()");
  await waitFor("document.querySelector('.studio-chat button[type=submit]')?.disabled===true");
  await evaluate("document.querySelector('.studio-attachment-consent input').click()");
  await waitFor("document.querySelector('.studio-chat button[type=submit]')?.disabled===false");
  await evaluate(`(()=>{const input=document.querySelector('.studio-token-budget input');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,'۱۲۳');input.dispatchEvent(new Event('input',{bubbles:true}));})()`);
  const archiveConsent = "document.querySelector('#studio-retain-command-logs')";
  assert.equal(await evaluate(`${archiveConsent}.checked`),false);
  await evaluate(`${archiveConsent}.click()`);
  await click('Send in this session', chatScope);
  await waitFor("document.querySelector('.studio-chat .studio-chat-transcript')?.textContent.includes('این دلیل را بیشتر توضیح بده')");
  assert.deepEqual(await evaluate("window.testCalls.filter(call=>call.command==='start_studio_chat').at(-1).args"),
    {projectId:'project-a',profileId:'b',threadId:'fixture-thread',prompt:followup,options:{attachmentIds:[],shareExternal:false,
      reviewChanges:true,skillIds:['b'.repeat(64)],shareExternalSkills:true,tokenBudget:123,retainCommandLogs:true}});
  await waitFor("document.querySelector('.studio-chat .studio-chat-transcript [aria-label=\"Message skills\"]')?.textContent.includes('$home-fixture')");
  console.log('PASS: scoped skill list, safe metadata, search, disabled state, and external skill consent');
  await evaluate("window.streamStudioChat(''); window.requestStudioApproval(7)");
  await waitFor("document.querySelector('.studio-approval pre')?.textContent.includes('+<b>safe</b>')");
  assert.equal(await evaluate("document.querySelector('.studio-approval pre b') !== null"), false);
  await click('Decline request', "document.querySelector('.studio-approval')");
  await waitFor("!document.querySelector('.studio-approval')");
  await evaluate("window.requestStudioApproval(8)");
  await waitFor("document.querySelector('.studio-approval pre') !== null");
  await click('Approve these changes once', "document.querySelector('.studio-approval')");
  await waitFor("!document.querySelector('.studio-approval')");
  assert.deepEqual(await evaluate("window.testCalls.filter(call=>call.command==='resolve_studio_approval').map(call=>call.args)"),
    [{projectId:'project-a',profileId:'b',id:'2',approvalId:7,accept:false},
      {projectId:'project-a',profileId:'b',id:'2',approvalId:8,accept:true}]);
  console.log('PASS: opt-in file review, safe diff rendering, and job-scoped one-time decisions');
  await evaluate("window.streamStudioTokens(125,221)");
  await waitFor("document.querySelector('.studio-token-usage')?.textContent.includes('Reported usage reached the token limit')");
  assert.equal(await evaluate("document.querySelector('.studio-token-usage dt').textContent"), 'Turn tokens');
  assert.equal(await evaluate("document.querySelector('.studio-token-usage dd').textContent === (125).toLocaleString()"),true);
  await click('Studio token report', chatScope);
  await waitFor("document.querySelector('.studio-token-history p')?.textContent.includes('Logged tokens for this project and account')");
  assert.deepEqual(await evaluate("window.testCalls.filter(call=>call.command==='read_studio_token_ledger').at(-1).args"),
    {projectId:'project-a',profileId:'b',threadId:'fixture-thread'});
  console.log('PASS: localized token limit, live usage, and scoped persisted usage view');
  await evaluate("window.streamStudioChat('پاسخ پیگیری', 'completed')");
  await waitFor("document.querySelector('.studio-chat [role=status]')?.textContent.includes('Response complete.') || [...document.querySelectorAll('.studio-chat [role=status]')].some(item=>item.textContent.includes('Response complete.'))");
  assert.equal(await evaluate(`${archiveConsent}.checked`),false);
  assert.equal(await evaluate("window.testCalls.some(call=>call.command==='list_studio_command_logs')"),false);
  await evaluate("document.querySelector('.studio-command-archive summary').click()");
  const archive = "document.querySelector('.studio-command-archive')";
  await waitFor(`${archive}.textContent.includes('Saved <b>command</b>')`);
  assert.deepEqual(await evaluate("window.testCalls.find(call=>call.command==='list_studio_command_logs').args"),
    {projectId:'project-a',profileId:'b',threadId:'fixture-thread'});
  assert.equal(await evaluate(`${archive}.querySelector('b')===null`),true);
  await click('Saved <b>command</b>', archive);
  await waitFor(`${archive}.querySelector('pre')?.textContent==='First <b>safe</b> page'`);
  assert.equal(await evaluate(`${archive}.querySelector('pre b')===null`),true);
  assert.equal(await evaluate(`${archive}.textContent.includes('Exit code 7') && ${archive}.textContent.includes('sensitive information')`),true);
  await click('Next log page', archive);
  await waitFor(`${archive}.querySelector('pre')?.textContent==='Second page · پایان'`);
  assert.deepEqual(await evaluate("window.testCalls.filter(call=>call.command==='read_studio_command_log').at(-1).args"),
    {projectId:'project-a',profileId:'b',request:{threadId:'fixture-thread',intent:'2',commandId:'archived-command',offset:8192}});
  await click('Previous log page', archive);
  await waitFor(`${archive}.querySelector('pre')?.textContent==='First <b>safe</b> page'`);
  console.log('PASS: opt-in command log archive, authorized scope, redaction status and text-only pagination');
  await waitFor("Array.from(document.querySelectorAll('.studio-session-scope button')).some(button=>button.textContent==='New conversation'&&!button.disabled)");
  await click('New conversation', studioScope);
  await waitFor("document.querySelector('.studio-chat .studio-chat-transcript')===null && document.querySelector('#studio-prompt')?.disabled===false");
  assert.equal(await evaluate("document.querySelector('.studio-command-archive')===null"),true);
  console.log('PASS: open saved history, paginate, send a scoped follow-up and return to a new conversation');
  await selectStudioAccount('a');
  await waitFor(`${studioScope}.textContent.includes('Authorize this account')`);
  assert.equal(await evaluate(`${studioScope}.querySelector('.studio-session-list')===null`), true);
  assert.equal(await evaluate(`${studioScope}.querySelector('.studio-compatibility')===null`), true);
  assert.equal(await evaluate("window.testCalls.some(call=>call.command==='switch_profile')"), false);
  console.log('PASS: explicit account consent, mismatched sign-in, and scope isolation in Workspace');
  assert.equal(await evaluate("window.testCalls.some(call=>call.command==='check_studio_runtime')"),false);
  await evaluate("document.querySelector('.studio-runtime-check summary').click()");
  await evaluate("document.querySelector('.studio-runtime-check button').click()");
  await waitFor("document.querySelector('.studio-runtime-check button').disabled");
  await evaluate("window.completeStudioCheck()");
  await waitFor("document.querySelector('.studio-runtime-check [role=status]')?.textContent.includes('Codex connected')");
  assert.equal(await evaluate("Object.keys(window.testCalls.find(call=>call.command==='check_studio_runtime').args).length"),0);
  await noErrors();
  await navigate('studio-error');
  await waitFor("document.querySelectorAll('nav button').length===4");
  await evaluate(`(()=>{const select=document.querySelector('select');Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(select,'fa');select.dispatchEvent(new Event('change',{bubbles:true}));document.querySelector('.app-navigation button:first-child').click();})()`);
  await waitFor("document.documentElement.dir==='rtl'&&document.querySelector('h1')?.textContent.length>0");
  await evaluate("document.querySelector('.studio-runtime-check summary').click();document.querySelector('.studio-runtime-check button').click()");
  await waitFor("document.querySelector('.studio-runtime-check [role=status]')?.textContent.trim().length>0&&!document.querySelector('.studio-runtime-check [role=status]').textContent.includes('Codex connected')");
  await noErrors();
  console.log('PASS: experimental workspace gating, explicit probe, loading, success and localized capability error');
} finally { socket.close(); }
