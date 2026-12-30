
const fs=require('fs'); const assert=require('assert');
const app=fs.readFileSync(__dirname+'/../ui/app.js','utf8');
const start=app.indexOf('// ==================== TEAPOT'); const end=app.indexOf('(async () => {\n  await refreshAll(true);');
const block=app.slice(start,end);
global.window={}; global.HomePlanner=require('../ui/home_planner.js');
const out={}; global.document={getElementById:id=>(out[id]=out[id]||{innerHTML:''})};
global.localStorage={getItem:()=>null,setItem(){}};
global.grouped=n=>String(n).replace(/\B(?=(\d{3})+(?!\d))/g,' '); global.esc=s=>String(s??'').replace(/[&<>"']/g,c=>'&#'+c.charCodeAt(0)+';');
global.lastJson={}; global.hashData=o=>JSON.stringify(o); global.invoke=async()=>({});
const code=block+'\nglobalThis.__h={renderHome,setStatic:v=>homeStatic=v,setState:v=>homeState=v,opts:homeOpts};';
(0,eval)(code);
const n=HomePlanner.normName; const fr=(name,obtain,item_id=null)=>({key:n(name),name,item_id,obtain});
const data={sets:[{name:'Small Set',place:'indoor',characters:['Amber','Kaeya'],components:[{name:'Chair',qty:2},{name:'Table',qty:1}]},
 {name:'Special Set',characters:['Jean'],components:[{name:'Mirror Lamp',qty:1}]}],
 furnishings:[fr('Small Set',{depot:{list:240,discounted:180}}),fr('Chair',{depot:{list:160,discounted:120}},2000),fr('Table',{depot:{list:80}},2001),
 fr('Special Set',{depot:{list:240,discounted:180}}),fr('Mirror Lamp',{special:[{kind:'Adeptal Mirror',detail:'Round 3'}]})]};
__h.setStatic(data);
__h.setState({owned:{2000:1},characters:['Amber','Kaeya','Jean'],marks:{learned_sets:[],learned_blueprints:[],claimed:[]},decoded:{bag:true,blueprints:false,sets:false,gifts:false,placed:false}});
__h.renderHome();
const html=out['page-home'].innerHTML;
assert(html.includes('Small Set')); assert(html.includes('380 монет')); assert(html.includes('Adeptal Mirror: Round 3'));
assert(html.includes('вручную'));
__h.setStatic({sets:[],furnishings:[]}); __h.renderHome(); assert(out['page-home'].innerHTML.includes('gen_furnishing_data.py'));
console.log('home page render: ok');
