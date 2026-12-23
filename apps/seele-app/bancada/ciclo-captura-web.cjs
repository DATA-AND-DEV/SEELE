// Executa o transmissor do produto com falhas e eventos atrasados determinísticos.
const fs=require('node:fs'),vm=require('node:vm'),assert=require('node:assert/strict');
const context=vm.createContext({console,Uint8Array,Promise,setTimeout,clearTimeout});
vm.runInContext(fs.readFileSync(require('node:path').join(__dirname,'../ui/compartilhar-web.js'),'utf8'),context);
const factory=vm.runInContext('criarATransmissaoDoNavegador',context);
const tick=()=>new Promise(ok=>setImmediate(ok));
function track(kind){return {kind,readyState:'live',listeners:{},addEventListener(n,cb){this.listeners[n]=cb;},stop(){this.readyState='ended';},ended(){this.readyState='ended';this.listeners.ended?.();},getSettings(){return {width:640,height:360};}};}
function media(){const tracks=[track('video'),track('audio')];return {getTracks:()=>tracks,getVideoTracks:()=>[tracks[0]],getAudioTracks:()=>[tracks[1]]};}
// O servidor que ignora o pedido calado (um `seeled` de antes da 2.0.7, com a
// conta aberta em outro lugar): no prazo, a captura solta, o servidor ouve o
// parar e quem apertou lê o que houve. Com resposta, o prazo não faz nada.
async function semResposta(){
 const relogios=new Map();let proximo=0;
 const ctx=vm.createContext({console:{...console,warn(){}},Uint8Array,Promise,setTimeout(fazer,ms){relogios.set(++proximo,{fazer,ms});return proximo;},clearTimeout(id){relogios.delete(id);}});
 for(const arquivo of ['frases.js','compartilhar-web.js'])vm.runInContext(fs.readFileSync(require('node:path').join(__dirname,'../ui',arquivo),'utf8'),ctx);
 const vencer=()=>{const [[id,{fazer,ms}]]=[...relogios];relogios.delete(id);assert.equal(ms,5000);fazer();};
 for(const camera of [false,true]){
  const pedidos=[],eventos=[];
  const tx=vm.runInContext('criarATransmissaoDoNavegador',ctx)({sessao:{atender(cmd){pedidos.push(cmd);return {resposta:null};},abrirUmFluxo:()=>new Promise(()=>{})},wasm:{},eu:()=>1,emitir:e=>eventos.push(e)});
  const calada=media();tx.comecar(calada,{},{camera});assert.equal(relogios.size,1,'o pedido saiu sem prazo');vencer();
  assert.equal(tx.noAr,false,'sem resposta, a transmissão ficou esperando para sempre');
  assert.ok(calada.getTracks().every(t=>t.readyState==='ended'),'a captura ficou acesa sem ninguém ver');
  assert.equal(pedidos.at(-1),'parar_de_compartilhar','um nome atrasado poria a tela no ar depois do aviso');
  const [{ScreenClosed:fim}]=eventos;assert.equal(eventos.length,1);assert.equal(fim.screen,0);assert.equal(fim.camera,camera);
  assert.match(fim.erro,/O servidor não respondeu ao pedido[^]*Saia deste servidor, entre de novo/);
  tx.comecar(media(),{},{camera});tx.aoDobrar({ScreenShareStarted:{person:1,screen:10}});
  if(relogios.size)vencer();assert.equal(tx.noAr,true,'a transmissão respondida caiu no prazo');tx.parar();
  assert.equal(relogios.size,0,'sobrou prazo depois de parar');
  // O servidor recusa por permissão: a captura solta na hora, sem segunda frase.
  const recusada=media(),falas=eventos.length;tx.comecar(recusada,{},{camera});
  tx.aoDobrar({Alert:{severity:'Warning',reason:'RateLimited',operator_text:null}});assert.equal(tx.noAr,true,'outro aviso derrubou o pedido');
  tx.aoDobrar({Alert:{severity:'Warning',reason:'PermissionDenied',operator_text:null}});
  assert.ok(recusada.getTracks().every(t=>t.readyState==='ended'),'recusada, a captura ficou acesa');
  assert.equal(relogios.size,0,'recusada, o prazo ainda diria «não respondeu»');assert.equal(tx.noAr,false);
  assert.equal(pedidos.at(-1),'parar_de_compartilhar');assert.equal(eventos.length,falas,'a recusa ganhou uma segunda frase');
  tx.comecar(media(),{},{camera});tx.aoDobrar({ScreenShareStarted:{person:1,screen:11}});
  tx.aoDobrar({Alert:{severity:'Warning',reason:'PermissionDenied',operator_text:null}});assert.equal(tx.noAr,true,'a recusa de outro pedido derrubou a tela no ar');tx.parar();
 }
}
(async()=>{
 let fail=false,openReject;const calls=[];
 const tx=factory({sessao:{atender(cmd){calls.push(cmd);if(fail&&cmd==='compartilhar_tela')return {erro:'recusado'};return {resposta:cmd==='codificacao_da_tela'?{largura:640,altura:360}:[]};},abrirUmFluxo(){return new Promise((ok,bad)=>{openReject=bad;});}},wasm:{},eu:()=>1,emitir(){}});
 const rejected=media();fail=true;assert.throws(()=>tx.comecar(rejected,{}));assert.equal(tx.noAr,false);assert.ok(rejected.getTracks().every(t=>t.readyState==='ended'));fail=false;
 const first=media();tx.comecar(first,{});first.getAudioTracks()[0].ended();assert.equal(tx.noAr,true,'áudio terminar não encerra vídeo');
 tx.aoDobrar({ScreenShareStarted:{person:1,screen:10}});await tick();
 tx.parar();const second=media();tx.comecar(second,{});first.getVideoTracks()[0].ended();assert.equal(tx.noAr,true,'ended antigo não encerra nova captura');
 openReject(new Error('abertura antiga falhou'));await tick();assert.equal(tx.noAr,true,'falha atrasada não encerra reinício');
 second.getVideoTracks()[0].ended();assert.equal(tx.noAr,false);assert.ok(second.getTracks().every(t=>t.readyState==='ended'));
 tx.parar();assert.equal(tx.noAr,false);
 await semResposta();
 console.log('ciclo captura: recusa libera faixas, fim do áudio, fim atrasado, abertura atrasada, fim do vídeo, parada repetida, servidor sem resposta e pedido recusado OK');
})().catch(e=>{console.error(e);process.exitCode=1;});
