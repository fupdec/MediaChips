/** Synthetic Chromium fixture using the real grid/progressive composables; no user library or API. */
import {execFileSync} from 'node:child_process'
import {createServer} from 'vite'
import {chromium} from '@playwright/test'
import {fileURLToPath} from 'node:url'
import assert from 'node:assert/strict'
import {transpileModule,ModuleKind,ScriptTarget} from 'typescript'

const root = fileURLToPath(new URL('../', import.meta.url))
const baseline = 'fc0871c92aafb0a65bf28f2c5dddab1619e68b1f'
const before = execFileSync('git', ['show', `${baseline}:src/composable/useVirtualGridWindow.ts`], {cwd: root, encoding: 'utf8'})
const entry = `
import {computed,createApp,defineComponent,h,nextTick,reactive,ref,watch} from 'vue'
import {useVirtualGridWindow} from '/__bench_virtual_before.ts'
import {useProgressiveItems} from '/src/composable/useProgressiveItems.ts'
import {useResponsiveGridLayout} from '/src/composable/useResponsiveGridLayout.ts'
import {getInitialGridRenderCount,getLayoutMetrics} from '/src/utils/gridLayout.ts'
window.roWarnings=0
window.addEventListener('error',event=>{if(event.message?.includes('ResizeObserver loop'))window.roWarnings++})
const mode=new URLSearchParams(location.search).get('mode')
const source=ref(Array.from({length:96},(_,id)=>({id})))
const heights=reactive({})
const scroll=document.querySelector('.main-scroll')
const image='data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="320" height="140"><rect width="320" height="140" fill="slategray"/></svg>')
const Card=defineComponent({props:['item'],setup(props){return()=>h('article',{class:'card','data-id':props.item.id,style:{height:(heights[props.item.id]||215+(props.item.id%5)*20)+'px'}},[
 h('img',{src:image,alt:'',width:320,height:140}),h('strong','Card '+props.item.id),
 h('div',{class:'chips'},Array.from({length:8+props.item.id%8},(_,i)=>h('span','Tag '+i)))])}})
let state,columns
const started=performance.now()
createApp({setup(){
 const el=ref(null), options=computed(()=>({size:3,gapSize:'auto',imageGrid:false,wideImage:false,lineGrid:false,chipsGrid:false,lockRowHeight:false,totalCount:50000}))
 const responsive=useResponsiveGridLayout(el,options)
 columns=computed(()=>getLayoutMetrics(responsive.containerWidth.value||1100,options.value).columnCount)
 const budget=ref(mode==='after'?getInitialGridRenderCount(innerWidth,720,options.value):3)
 watch(responsive.containerWidth,width=>{if(mode==='after')budget.value=getInitialGridRenderCount(width,720,options.value)},{flush:'sync'})
 const progressive=useProgressiveItems(source,ref(0),ref(true),3,budget)
 const virtual=mode==='virtual-before'?useVirtualGridWindow(computed(()=>source.value),el,options):null
 state={progressive,virtual}
 return()=>h('div',{ref:el,class:'grid',style:{...responsive.gridStyle.value,display:virtual?'block':'grid',gridTemplateColumns:'repeat('+columns.value+',minmax(0,1fr))',gap:'8px',minHeight:virtual?virtual.totalGridHeight.value+'px':undefined,overflowAnchor:virtual?'none':undefined}},virtual?[
  h('div',{style:{height:virtual.topSpacer.value+'px'}}),...virtual.visibleRows.value.map(row=>h('div',{key:row.index,class:'virtual-grid-row','data-row-index':row.index,style:{display:'grid',gridTemplateColumns:'repeat('+columns.value+',minmax(0,1fr))',gap:'8px',marginBottom:'8px',minHeight:row.contentMinHeight?row.contentMinHeight+'px':undefined}},row.items.map(item=>h(Card,{item,key:item.id})))),h('div',{style:{height:virtual.bottomSpacer.value+'px'}})
 ]:progressive.renderedItems.value.map(item=>h(Card,{item,key:item.id})))
}}).mount('#app')
const frames=async(n=2)=>{for(let i=0;i<n;i++)await new Promise(requestAnimationFrame)}
let firstCardMs=null
const poll=()=>{
 if(getComputedStyle(document.querySelector('.grid')).visibility==='hidden'){requestAnimationFrame(poll);return}
 const bounds=scroll.getBoundingClientRect(),cards=[...document.querySelectorAll('.card')]
 const near=cards.filter(card=>{const r=card.getBoundingClientRect();return r.top<bounds.bottom&&r.bottom>bounds.top})
 if(firstCardMs===null&&near.length)firstCardMs=performance.now()-started
 const rows=new Map()
 for(const card of near){const top=Math.round(card.getBoundingClientRect().top);rows.set(top,(rows.get(top)||0)+1)}
 const filled=near.length>0&&[...rows.values()].every(n=>n===columns.value)&&Math.max(...near.map(card=>card.getBoundingClientRect().bottom))>=bounds.bottom
 if(filled&&near.every(card=>card.querySelector('img').complete)){
  const result={firstCardMs,viewportFilledMs:performance.now()-started,mountedAtFill:cards.length,visibleAtFill:near.length,columns:columns.value}
  requestAnimationFrame(()=>{window.result=result})
 }else requestAnimationFrame(poll)
}
requestAnimationFrame(poll)
window.checkNearby=async()=>{
 while(state.progressive.isRendering.value)await frames()
 const first=document.querySelector('[data-id="0"]')
 source.value.push(...Array.from({length:24},(_,i)=>({id:96+i})))
 await nextTick()
 while(state.progressive.isRendering.value)await frames()
 const retained=first===document.querySelector('[data-id="0"]')
 scroll.scrollTop=450
 await frames(8)
 const bounds=scroll.getBoundingClientRect()
 const anchor=[...document.querySelectorAll('.card')].find(card=>card.getBoundingClientRect().top>=bounds.top&&card.getBoundingClientRect().top<bounds.bottom)
 const top=anchor.getBoundingClientRect().top
 heights[0]=500
 await nextTick();await frames(8)
 return {resizeObserverWarnings:window.roWarnings,retainedOnAppend:retained,anchorDriftPx:Math.abs(anchor.getBoundingClientRect().top-top),scrollTop:scroll.scrollTop,mountedAfterAppend:document.querySelectorAll('.card').length}
}
`
const html = '<!doctype html><html><head><style>body{margin:0;font:14px sans-serif}.main-scroll{width:1100px;height:720px;overflow:auto}.grid{width:100%}.card{box-sizing:border-box;padding:8px;border:1px solid gray;overflow:hidden}.card img{display:block;width:100%;height:140px;object-fit:cover}.card strong{display:block;margin:8px 0}.chips{display:flex;flex-wrap:wrap;gap:4px}.chips span{padding:3px 6px;background:lightgray;border-radius:8px}</style></head><body><main class="main-scroll"><div id="app"></div></main><script type="module" src="/__bench_grid_entry.js"></script></body></html>'
const server = await createServer({root, appType: 'custom', logLevel: 'error', server: {host: '127.0.0.1', port: 0}, plugins: [{
  name: 'natural-grid-benchmark',
  resolveId(id) { if (id === '/__bench_virtual_before.ts' || id === '/__bench_grid_entry.js') return '\0'+id },
  load(id) { if (id === '\0/__bench_virtual_before.ts') return transpileModule(before,{compilerOptions:{module:ModuleKind.ESNext,target:ScriptTarget.ES2022}}).outputText; if (id === '\0/__bench_grid_entry.js') return entry },
  configureServer(vite) { vite.middlewares.use(async (req, res, next) => {
    if (!req.url?.startsWith('/__bench_grid?')) return next()
    try { res.setHeader('Content-Type', 'text/html');res.end(await vite.transformIndexHtml('/__bench_grid', html)) }
    catch (error) { next(error) }
  }) },
}]})
let browser
try {
  await server.listen()
  const port = server.httpServer.address().port
  browser = await chromium.launch({headless: true})
  const output = []
  for (const mode of ['virtual-before', 'regular-three', 'after']) {
    const samples = []
    for (let run = 0; run < 6; run++) {
      const page = await browser.newPage({viewport: {width: 1150, height: 800}})
      const errors = []
      page.on('pageerror', error => errors.push(error.message))
      await page.goto('http://127.0.0.1:'+port+'/__bench_grid?mode='+mode)
      await page.waitForFunction(() => window.result, null, {timeout: 15000})
      const timing = await page.evaluate(() => window.result)
      const nearby = await page.evaluate(() => window.checkNearby())
      assert.equal(nearby.retainedOnAppend, true)
      if (mode === 'after') assert.ok(nearby.anchorDriftPx <= 1, JSON.stringify(nearby))
      assert.deepEqual(errors, [])
      if (run) samples.push({...timing,...nearby})
      await page.close()
    }
    const median = key => [...samples].sort((a,b)=>a[key]-b[key])[2][key]
    output.push({mode,medianFirstCardMs:median('firstCardMs'),medianViewportFilledMs:median('viewportFilledMs'),samples})
  }
  console.log(JSON.stringify({baseline,browser:browser.version(),fixture:'1100px wide, 720px viewport, 96 synthetic variable-height cards, 24-card append, local SVG posters; real Vue grid/progressive composables',runs:5,warmup:1,results:output},null,2))
} finally { await browser?.close(); await server.close() }
