// A ponte do navegador: o `window.__TAURI__` da casca quando não há Tauri.
//
// ADR 0057 (o celular entra pelo navegador) e D-web-3 (o web app também no
// PC, com a casca de desktop). A casca é a mesma `ui/` do app, e ela fala com
// o resto do produto por dois verbos, `invoke` e `listen`
// (`base.js:36-37`). No app, quem os atende é o Rust; aqui, é esta ponte.
//
// # O primeiro script, e síncrono
//
// Ela é o primeiro `<script>` do `<head>` por duas razões:
// - **a marca da casca** (`data-casca` na raiz) tem de existir antes da
//   primeira pintura, e a CSP do pacote não deixa script inline (§9.2 do spec
//   da F8, aprovado pela orquestradora em 09/10);
// - o `base.js` lê `window.__TAURI__` na primeira linha.
//
// # O lugar se decide aqui, e só aqui
//
// O Tauri sempre injeta o `__TAURI_INTERNALS__` (o `__TAURI__` depende do
// `withGlobalTauri`). **Um `__TAURI__` que já existe sem ele é o duble de uma
// bancada** (`bancada/*.cjs`, `tools/carga-da-casca.py`,
// `tools/bancada-do-celular.py`), escrito antes deste script: a ponte não o
// troca, e a marca fica com quem a pôs.
//
// **Por quê:** o duble faz o papel do desktop. Se a ponte o trocasse, a
// bancada passaria a medir a ponte no lugar da casca do desktop que ela finge,
// e os roteiros de `tools/roteiros/` e o G3 da F8 (o desktop igual pixel a
// pixel) deixariam de provar o que dizem. E a marca que a
// `bancada-do-celular.py` escolhe seria trocada pelo critério da ponte. Achado
// ao escrever o lote A: essas ferramentas põem o duble antes do primeiro
// `<script src=`, que passou a ser este.
//
// Quem mais precisa saber onde está lê `PONTE_NO_LUGAR_DO_TAURI` (o
// `executorDoMod`, em `mods-runtime.js`: sob um duble, o executor é o nativo,
// como no desktop que ele finge). `tests/web.rs` segura que ninguém mais lê o
// Tauri para isso, e a bancada `ponte-web.cjs` prova a regra nos três lugares.
//
// # As listas
//
// Cada comando que a casca chama cai numa lista, e numa só
// (`tests/web.rs` confere contra a casca, e contra o `main.rs` o que mexe na
// hospedagem):
// - `COMANDOS_DA_PONTE`: atendidos nas duas cascas;
// - `SO_NA_CASCA_LARGA`: atendidos no PC, e recusados com a frase no celular
//   (`F4/ponte-no-pc.md`);
// - `RECUSAS_NOMEADAS`: recusados nas duas, com a frase;
// - `NEUTROS_DE_QUEM_NAO_HOSPEDA`: mexem na hospedagem, e respondem sempre o
//   que o desktop responde a quem não hospeda.
//
// Havia uma sexta, `ATENDIDOS_APESAR_DA_HOSPEDAGEM`, só com o `disconnect`, que
// derrubava a hospedagem no desktop. Desde a tarefa 19 da F7 ele desmonta só a
// sessão, e é um atendido comum: a lista saiu inteira, com o ramo dela no guarda,
// porque uma lista vazia que o guarda ainda lê é onde um comando se esconde.
//
// **E `AINDA_A_FAZER`**: os atendidos que ainda não têm corpo, cada um com a
// tarefa do plano que o traz. Chamado, um deles volta com
// `AindaNaoNoNavegador`, e não com um silêncio. A lista encolhe a cada lote, e
// o pacote da página (3.6) só sai com ela vazia.
//
// # A sessão
//
// O `connect` abre a sessão pelo navegador (`sessao-web.js`, Tarefa 2.6): a
// WebTransport para o servidor do link, e a ligação do `.wasm` no meio. Os
// comandos da sessão vão ao `.wasm` (`seele_web::comandos`) por
// `pelaSessao`, que faz em cada um o que o método da FFI faz; aqui ficam só o
// que é do navegador — a voz da página, as escolhas guardadas na origem, a
// espera do `peso_da_linha`.
//
// # O que volta
//
// O mesmo formato do Tauri: a resposta, ou a rejeição com o valor do erro.
// As da ponte são três, nomeadas como os erros do Rust:
// - `{ RecusaDaPonte: { comando, frase } }`;
// - `{ AindaNaoNoNavegador: { comando, tarefa } }`;
// - `{ ComandoDesconhecido: { comando } }`, que o guarda impede de existir.
// Sem sessão, o que pede uma volta com `"NotConnected"`, como no desktop.
//
// **Nada disso é silencioso.** A primeira vez que um comando volta assim, a
// ponte o diz no console, e `CONTAS_DA_PONTE` guarda quantas vezes
// (`CHAMADAS_DA_PONTE`, quantas vezes cada um foi chamado): é por elas que a
// bancada `ponte-sem-gesto.cjs` sabe o que a casca chama sozinha, e se ela
// bateu numa recusa.

/**
 * A ponte está no lugar do Tauri: nem o Tauri, nem um duble de bancada.
 * Decidido uma vez, na carga.
 */
const PONTE_NO_LUGAR_DO_TAURI = !("__TAURI_INTERNALS__" in globalThis) && !("__TAURI__" in globalThis);

// ------------------------------------------------------------------- as frases

const RECUSA_HOSPEDAR = "Para criar um servidor, use o app do SEELE no computador.";
const RECUSA_PORTARIA = "Quem aprova pedidos para entrar é o dono do servidor, pelo app.";
const RECUSA_REDE = "Pelo navegador não dá para receber conexões. Use o app do SEELE.";
const RECUSA_MODS = "Os mods são instalados e ativados pelo app de quem hospeda o servidor.";
const RECUSA_VERSOES = "Versões do servidor só no app do SEELE.";
const RECUSA_ATUALIZAR = "Nada para instalar: a página usa a própria versão.";
const RECUSA_SISTEMA = "Abra os ajustes do sistema por fora do navegador.";
// As saídas da gravação de tela negada pelo macOS (`gravacao_de_tela.rs`): a
// permissão guardada e a reabertura são do app. Num navegador quem pergunta
// pela tela é o navegador, e a caixa de compartilhar nem desenha estes botões.
const RECUSA_GRAVACAO_DE_TELA = "No navegador, quem pede permissão para mostrar a tela é o próprio navegador.";
const RECUSA_MODULO = "No navegador não precisa baixar nada para compartilhar a tela.";
const RECUSA_NATIVO = "Esta ação só existe no app do SEELE no computador.";
// A sala viva da F7 (`F4/ponte-no-pc.md`, «A sala viva da F7»).
const RECUSA_SALA = "Esta ação só existe no app do SEELE no computador.";
// REDE-RELAY-INICIO — a exceção revisada do guarda «a ui/ não oferece TURN».
// O relay da Cloudflare de cada um (CONFIGURAÇÕES › REDE): a chave mora no app
// instalado, e a página não a guarda nem usa relay nesta entrega (desenho de
// alcance, não-objetivos). A casca larga diz por quê no alto de REDE
// (`FRASES_DO_RELAY.naPagina`).
const RECUSA_RELAY = "O retransmissor na sua conta Cloudflare só existe no app do SEELE. A página não guarda a chave nem usa o retransmissor.";
// REDE-RELAY-FIM
// NUVEM-REDE-INICIO — a nuvem de voz e tela de quem hospeda (plano N4): o
// segredo do SFU mora no app de quem hospeda, e a página não hospeda.
const RECUSA_NUVEM = "A nuvem de voz e tela é configurada no app de quem hospeda. A página não guarda o segredo.";
// NUVEM-REDE-FIM
// A ponte de um amigo (desenho de alcance, §3): quem empresta o PC e quem
// aceita a ligação por ela é o app instalado, com a sala pessoal no ar.
const RECUSA_PONTE_DE_AMIGO = "Ligações pelo computador de um amigo só funcionam no app do SEELE: a página não empresta o computador nem atende por ele.";
// CONTA-APP-INICIO — a conta do app (CONFIGURAÇÕES › CONTA, `camada-conta.js`):
// a identidade e o cofre moram no disco do PC. A página fala com o serviço de
// contas pela seção dela (CONTA-WEB, `conta-web.js`), não por estes comandos.
const RECUSA_CONTA_DO_APP = "No navegador, entre na sua conta pela seção «Conta» desta página.";
// CONTA-APP-FIM
// A tecla de falar com outra janela na frente (`tecla_global.rs`): é um atalho
// do sistema, e a página não registra um. Ligá-la é recusado pelo nome; a
// pergunta pelo estado (`estado_da_tecla_global`) é atendida com `null`, que a
// tela lê como «aqui não há», e a opção não aparece. A casca larga diz por quê
// no alto de ATALHOS (`FRASES_DA_LARGA.tecla`).
const RECUSA_ATALHO = "Falar segurando uma tecla com outra janela aberta só funciona no app do SEELE.";

/** Recusados nas duas cascas: o comando e a frase. */
const RECUSAS_NOMEADAS = new Map([
  // O código do servidor vem da impressão, que o app lê da conexão; a página
  // não o mostra (a seção diz o resto sem ele).
  ["codigo_do_servidor_da_sessao", RECUSA_NATIVO],
  // O nome seele:// e as imagens guardadas dos servidores moram no cache e na
  // lista do app de PC; no navegador, o cartão fica com o código e sem banner.
  ["nomes_dos_servidores", RECUSA_NATIVO],
  ["selos_dos_servidores", RECUSA_NATIVO],
  ["banner_do_conhecido", RECUSA_NATIVO],
  ["icone_animado_do_conhecido", RECUSA_NATIVO],
  // A aparência real dos servidores da VPS vai para a lista do app de PC
  // (o conserto «banner antes»); a página não guarda imagens de servidores.
  ["trazer_aparencias_da_vps", RECUSA_NATIVO],
  // A aparência pública (ADR 0080): a sondagem antes do `Hello` grava na
  // lista do app de PC, e a escolha do dono só é oferecida no app.
  ["trazer_aparencias_publicas", RECUSA_NATIVO],
  ["definir_aparencia_publica", RECUSA_NATIVO],
  ["abrir_a_porta_no_firewall", RECUSA_REDE],
  ["abrir_ajustes_da_gravacao_de_tela", RECUSA_GRAVACAO_DE_TELA],
  ["abrir_ajustes_de_acessibilidade", RECUSA_SISTEMA],
  ["abrir_ajustes_do_microfone", RECUSA_SISTEMA],
  ["abrir_versao", RECUSA_VERSOES],
  // A pré-conferência de hospedar (E2 da 0.17): o navegador não hospeda.
  ["antes_de_hospedar", RECUSA_HOSPEDAR],
  ["apagar_pacote_do_cache", RECUSA_MODS],
  ["apagar_servidor", RECUSA_HOSPEDAR],
  // «Na VPS do SEELE» (desenho de 03/12/2026, pedaço F) mora na tela de
  // preparar, que é de quem hospeda pelo app: o navegador não cria servidor,
  // nem na frota.
  ["estado_do_premium", RECUSA_HOSPEDAR],
  ["hospedar_na_vps_do_seele", RECUSA_HOSPEDAR],
  // A imagem e o banner escolhidos ao criar (04/12/2026), recortados antes de
  // o servidor existir: também da tela de preparar, que o navegador não tem.
  ["recortar_icone_para_o_novo", RECUSA_HOSPEDAR],
  ["enviar_icone_animado_do_novo", RECUSA_HOSPEDAR],
  ["recortar_banner_para_o_novo", RECUSA_HOSPEDAR],
  ["esquecer_banner_do_novo", RECUSA_HOSPEDAR],
  ["enviar_banner_do_novo", RECUSA_HOSPEDAR],
  // O relatório da migração dos perfis é do banco de quem hospeda (0.19): a
  // casca só o dispensa depois de mostrá-lo, e no navegador ele nunca aparece.
  ["dispensar_relatorio", RECUSA_HOSPEDAR],
  ["aplicar_conjunto_de_mods", RECUSA_MODS],
  // O SALVAR do dono num servidor remoto (2.0.5) manda o conjunto com a versão
  // de cada pacote desta máquina: o navegador não guarda pacotes nem instala do
  // catálogo, e a gestão dele responde `fora` (abaixo).
  ["definir_mods_do_servidor", RECUSA_MODS],
  ["baixar_modulo_de_video", RECUSA_MODULO],
  ["baixar_versao", RECUSA_VERSOES],
  ["caminho_entre_pares", RECUSA_REDE],
  ["catalogo_de_mods", RECUSA_MODS],
  ["consentir_no_caminho_entre_pares", RECUSA_REDE],
  // A lista dos convites (ADR 0071) é do servidor que esta máquina hospeda.
  ["convites_do_server", RECUSA_PORTARIA],
  ["criar_convite_do_server", RECUSA_PORTARIA],
  ["criar_servidor", RECUSA_HOSPEDAR],
  ["ligar_tecla_global", RECUSA_ATALHO],
  ["decidir_pedido", RECUSA_PORTARIA],
  // Desfazer a escolha de MOD de um servidor guardado desta máquina (P1).
  ["desfazer_escolha_de_mod", RECUSA_HOSPEDAR],
  ["definir_senha_do_server", RECUSA_PORTARIA],
  // Quem pinta o servidor hospedado (tarefa 17f.0 da F3): escolher é de quem
  // hospeda, e o navegador não hospeda.
  ["escolher_atualizacao", RECUSA_ATUALIZAR],
  ["escolher_o_tema_do_servidor", RECUSA_MODS],
  ["hospedar", RECUSA_HOSPEDAR],
  ["instalar_atualizacao", RECUSA_ATUALIZAR],
  ["instalar_mod", RECUSA_MODS],
  ["ligar_portaria", RECUSA_PORTARIA],
  ["linhas_para_hospedar", RECUSA_HOSPEDAR],
  // O link do navegador é do servidor que esta máquina hospeda (D-web-6), e o
  // navegador não hospeda.
  ["link_do_navegador", RECUSA_HOSPEDAR],
  // O link curto do convite (ADR 0069) também é do servidor desta máquina.
  ["link_curto_do_convite", RECUSA_HOSPEDAR],
  ["mod_nativo_ativar", RECUSA_NATIVO],
  ["mod_nativo_colher", RECUSA_NATIVO],
  ["mod_nativo_encerrar", RECUSA_NATIVO],
  ["mod_nativo_entregar", RECUSA_NATIVO],
  ["mod_nativo_reservar", RECUSA_NATIVO],
  ["ocupacao_do_deposito", RECUSA_VERSOES],
  // A oferta da abertura e o refazer (abaixo) são da permissão do macOS, que
  // o navegador não tem: quem pede a permissão de mostrar a tela é ele.
  ["oferta_de_refazer_a_permissao", RECUSA_GRAVACAO_DE_TELA],
  ["onde_estou", RECUSA_SALA],
  ["pacotes_no_cache", RECUSA_MODS],
  ["para_entrar_pela_recusa", RECUSA_VERSOES],
  ["parar_de_hospedar", RECUSA_HOSPEDAR],
  ["pedidos_da_portaria", RECUSA_PORTARIA],
  // A cópia de segurança antes de converter (E2 da 0.17): é do banco de um
  // servidor desta máquina, e o navegador não hospeda.
  ["preparar_copia", RECUSA_HOSPEDAR],
  ["procurar_atualizacao", RECUSA_ATUALIZAR],
  ["procurar_atualizacao_ao_abrir", RECUSA_ATUALIZAR],
  ["novidade_ao_abrir", RECUSA_ATUALIZAR],
  ["fechar_aviso_de_atualizacao", RECUSA_ATUALIZAR],
  ["ver_o_que_mudou", RECUSA_ATUALIZAR],
  ["reabrir_o_app", RECUSA_GRAVACAO_DE_TELA],
  ["redefinir_permissao_de_tela", RECUSA_GRAVACAO_DE_TELA],
  ["refazer_permissao_de_tela", RECUSA_GRAVACAO_DE_TELA],
  // A regra da senha de um servidor novo é da tela de preparar, que só existe
  // em quem hospeda.
  ["regras_da_senha_do_server", RECUSA_HOSPEDAR],
  ["remover_versao", RECUSA_VERSOES],
  // As saídas de quem hospeda com um MOD de API antiga (o corte da API 6;
  // tarefa 13 do plano da F3, Step 5b): mexem no banco de um servidor guardado
  // desta máquina, e o navegador não guarda servidor.
  ["resolver_mod_de_api_antiga", RECUSA_HOSPEDAR],
  ["revogar_admissao", RECUSA_PORTARIA],
  ["revogar_convite_do_server", RECUSA_PORTARIA],
  ["servidor_hospedado", RECUSA_HOSPEDAR],
  ["servidores_guardados", RECUSA_HOSPEDAR],
  // REDE-RELAY-INICIO — a exceção revisada do guarda «a ui/ não oferece TURN»
  // (desenho de alcance, §2): aqui a página só RECUSA os comandos de REDE.
  ["aceitar_relay_cloudflare", RECUSA_RELAY],
  ["configurar_relay_cloudflare", RECUSA_RELAY],
  ["esquecer_relay_cloudflare", RECUSA_RELAY],
  ["relay_cloudflare", RECUSA_RELAY],
  ["testar_relay_cloudflare", RECUSA_RELAY],
  ["teto_do_relay_cloudflare", RECUSA_RELAY],
  // REDE-RELAY-FIM
  // NUVEM-REDE-INICIO — a nuvem de voz e tela (CONFIGURAÇÕES › REDE, plano N4).
  ["aceitar_nuvem_cloudflare", RECUSA_NUVEM],
  ["configurar_nuvem_cloudflare", RECUSA_NUVEM],
  ["criar_nuvem_cloudflare", RECUSA_NUVEM],
  ["esquecer_nuvem_cloudflare", RECUSA_NUVEM],
  ["nuvem_cloudflare", RECUSA_NUVEM],
  ["testar_nuvem_cloudflare", RECUSA_NUVEM],
  // NUVEM-REDE-FIM
  // A ponte de um amigo (CONFIGURAÇÕES › REDE e o aceite na tela).
  ["ligar_ponte_de_amigo", RECUSA_PONTE_DE_AMIGO],
  ["ponte_de_amigo", RECUSA_PONTE_DE_AMIGO],
  ["responder_aceite_da_ponte", RECUSA_PONTE_DE_AMIGO],
  ["teto_da_ponte_de_amigo", RECUSA_PONTE_DE_AMIGO],
  // A opção de quem hospeda «aceitar entradas por ponte de amigos» (A PORTA):
  // a página não hospeda.
  ["aceitar_entradas_pela_ponte", RECUSA_HOSPEDAR],
  ["entradas_pela_ponte", RECUSA_HOSPEDAR],
  // CONTA-APP-INICIO
  ["conta_apagar", RECUSA_CONTA_DO_APP],
  ["conta_aparelhos", RECUSA_CONTA_DO_APP],
  ["conta_conferir_frase", RECUSA_CONTA_DO_APP],
  ["conta_confirmar_email", RECUSA_CONTA_DO_APP],
  ["conta_confirmar_troca", RECUSA_CONTA_DO_APP],
  ["conta_criar", RECUSA_CONTA_DO_APP],
  ["conta_definir_url", RECUSA_CONTA_DO_APP],
  ["conta_desistir_da_troca", RECUSA_CONTA_DO_APP],
  ["conta_encerrar_aparelho", RECUSA_CONTA_DO_APP],
  ["conta_entrar", RECUSA_CONTA_DO_APP],
  ["conta_estado", RECUSA_CONTA_DO_APP],
  ["conta_exportar", RECUSA_CONTA_DO_APP],
  ["conta_frase_arquivada", RECUSA_CONTA_DO_APP],
  ["conta_mostrar_frase", RECUSA_CONTA_DO_APP],
  ["conta_nova_senha_pela_frase", RECUSA_CONTA_DO_APP],
  ["conta_recuperar_pela_frase", RECUSA_CONTA_DO_APP],
  ["conta_remover_identidade", RECUSA_CONTA_DO_APP],
  ["conta_sair", RECUSA_CONTA_DO_APP],
  ["conta_sincronizar", RECUSA_CONTA_DO_APP],
  ["conta_sugerir_palavra", RECUSA_CONTA_DO_APP],
  ["conta_tem_cloudflare", RECUSA_CONTA_DO_APP],
  ["conta_trocar_senha", RECUSA_CONTA_DO_APP],
  ["escolher_mostrar_selo", RECUSA_CONTA_DO_APP],
  // Os efeitos Premium que a conta mostra (2.0.6): são da conta do app; na
  // página, quem escolhe é o painel do site. Com a recusa de
  // `meus_efeitos`, o bloco some (`desenharMeusEfeitos`).
  ["meus_efeitos", RECUSA_CONTA_DO_APP],
  ["escolher_meus_efeitos", RECUSA_CONTA_DO_APP],
  ["esquecer_selos_dos_servidores", RECUSA_CONTA_DO_APP],
  ["marca_dos_efeitos", RECUSA_CONTA_DO_APP],
  // O Programa beta (2.0.3, CONFIGURAÇÕES › CONTA › Programa beta): a turma,
  // o convite, o canal e os agradecimentos são da conta do app. Com a recusa
  // de `turma_beta`, o bloco some (`desenharTurmaBeta`).
  ["turma_beta", RECUSA_CONTA_DO_APP],
  ["aceitar_convite_beta", RECUSA_CONTA_DO_APP],
  ["escolher_canal_beta", RECUSA_CONTA_DO_APP],
  ["agradecimentos_beta", RECUSA_CONTA_DO_APP],
  ["sair_da_turma_beta", RECUSA_CONTA_DO_APP],
  // CONTA-APP-FIM
]);

const SO_NO_PC_MODERAR = "Para moderar e administrar, use o computador (app ou navegador).";
const SO_NO_PC_TECLA = "No celular, use o botão «Segure para falar».";
const SO_NO_PC_RUIDO = "No celular, a redução de ruído é a do navegador.";
const SO_NO_PC_SAIDA = "No celular, o som sai pelo alto-falante ou fone escolhido no sistema.";
const SO_NO_PC_ARRASTAR = "No celular, escolha o arquivo pelo botão de anexar.";
const SO_NO_PC_COMPARTILHAR = "Compartilhar a tela só pelo computador.";
const SO_NO_PC_CAMERA = "Por enquanto, ligar a câmera só pelo computador. No celular dá para ver a câmera dos outros.";
const SO_NO_PC_TESTE = "No celular, o microfone só liga dentro de uma sala de voz.";

/**
 * Atendidos no PC (a casca larga, D-web-3) e recusados no celular, com a
 * frase do celular.
 */
const SO_NA_CASCA_LARGA = new Map([
  ["abrir_teste_de_microfone", SO_NO_PC_TESTE],
  ["ajustar_limites_da_tela", SO_NO_PC_COMPARTILHAR],
  ["ajustar_reducao_de_ruido", SO_NO_PC_RUIDO],
  ["apagar_linha", SO_NO_PC_MODERAR],
  ["apagar_voice_room", SO_NO_PC_MODERAR],
  ["aplicar_icone_do_server", SO_NO_PC_MODERAR],
  ["aplicar_imagem_recortada_do_server", SO_NO_PC_MODERAR],
  ["banidos", SO_NO_PC_MODERAR],
  ["banir_pessoa", SO_NO_PC_MODERAR],
  ["codificacao_da_camera", SO_NO_PC_CAMERA],
  ["compartilhar_camera", SO_NO_PC_CAMERA],
  ["cancelar_previas_de_tela", SO_NO_PC_COMPARTILHAR],
  ["compartilhar_tela", SO_NO_PC_COMPARTILHAR],
  ["criar_linha", SO_NO_PC_MODERAR],
  ["criar_voice_room", SO_NO_PC_MODERAR],
  ["desbanir_pessoa", SO_NO_PC_MODERAR],
  ["descrever_arquivo", SO_NO_PC_ARRASTAR],
  ["escolher_imagem_do_server_para_recortar", SO_NO_PC_MODERAR],
  ["escolher_saida", SO_NO_PC_SAIDA],
  ["escolher_tecla_de_falar", SO_NO_PC_TECLA],
  ["estado_do_teste_de_microfone", SO_NO_PC_TESTE],
  ["exclusao_do_som_da_captura", SO_NO_PC_COMPARTILHAR],
  ["expulsar_pessoa", SO_NO_PC_MODERAR],
  ["listar_banidos", SO_NO_PC_MODERAR],
  ["fontes_de_tela", SO_NO_PC_COMPARTILHAR],
  ["modulo_de_video_a_baixar", SO_NO_PC_COMPARTILHAR],
  ["monitorar_o_microfone", SO_NO_PC_TESTE],
  ["mover_pessoa", SO_NO_PC_MODERAR],
  ["parar_de_compartilhar", SO_NO_PC_COMPARTILHAR],
  ["pedir_permissao_de_tela", SO_NO_PC_COMPARTILHAR],
  ["permissao_de_tela", SO_NO_PC_COMPARTILHAR],
  ["peso_da_linha", SO_NO_PC_MODERAR],
  ["previa_de_tela", SO_NO_PC_COMPARTILHAR],
  ["renomear_linha", SO_NO_PC_MODERAR],
  ["renomear_server", SO_NO_PC_MODERAR],
  ["renomear_voice_room", SO_NO_PC_MODERAR],
  ["saida_escolhida", SO_NO_PC_SAIDA],
  ["saidas", SO_NO_PC_SAIDA],
  ["tirar_icone_do_server", SO_NO_PC_MODERAR],
  // O banner do servidor (protocolo 18, `banner-do-servidor.js`): trocar é
  // administrar, como a imagem.
  ["escolher_banner_para_recortar", SO_NO_PC_MODERAR],
  ["enviar_banner_do_servidor", SO_NO_PC_MODERAR],
  ["tirar_banner_do_servidor", SO_NO_PC_MODERAR]
]);

/**
 * **Atendidos só para os scripts da própria página**, que chamam
 * `invocarNaPonte` direto, e nunca pelo `invoke` da casca (por isso ficam fora
 * das listas que `tests/web.rs` confere contra o que a casca chama). O
 * `focar_voz`: a conversa pessoal da página (`pessoal-web-entrada.js`) cede a
 * voz do servidor ao aceitar; o botão «Trazer a voz para cá», que o chamava
 * pela casca, saiu na troca de chamada da 2.0.
 */
const COMANDOS_DA_PAGINA = new Set(["focar_voz"]);

/** Atendidos nas duas cascas. */
const COMANDOS_DA_PONTE = new Set([
  // O convite por nome (emenda de 03/12/2026 ao ADR 0069): `resolverONomeNaPagina`.
  "resolver_nome",
  // Os servidores da VPS da conta aberta na página, para a tela inicial
  // (`contaDaPagina().servidoresNaVps()`; relato do dono de 05/12).
  "servidores_na_vps_da_conta",
  "avisos_dos_dados_locais",
  "meu_codigo", "amigos", "imagens_do_amigo", "contatos_da_agenda", "adicionar_amigo", "tirar_dos_amigos",
  "dar_nome_na_agenda", "bloquear", "estado_da_sala", "receber_ligacoes", "atender", "recusar", "encerrar_a_ligacao",
  "tela_cheia",
  "abertura", "abrir_no_navegador", "abrir_o_teste_de_rede", "aceitar_mods", "aceite_de_mods",
  "aceites_de_mods", "ajustar_sensibilidade_da_voz", "ajustar_volume_da_tela",
  "analisar_convite", "apelido_local", "apis_de_mod_aceitas", "assistir",
  "atualizacao_que_nao_pegou", "busca_andar", "busca_limpar", "buscar",
  "calar_a_tela", "cancelar_ligacao", "codigo_do_mod", "conferir_aceite_dos_mods", "conferir_esta_versao", "conhecidos",
  "connect", "consentir_previa", "controles_da_voz", "descartar_mensagem",
  "destino_do_anexo", "disconnect", "dispensar_aviso", "editar_mensagem", "encerrar_sessao",
  "sessoes", "ver_sessao",
  "pedir_cargos", "explicar_permissoes", "prever_cargo", "criar_cargo", "editar_cargo",
  "mover_cargo", "apagar_cargo", "atribuir_cargo", "revogar_cargo",
  "dominios_de_gif", "enter_voice_room", "enviar_anexo", "enviar_imagem_mod",
  "escolher_apelido", "escolher_apelido_local", "escolher_arquivo",
  "escolher_microfone", "escolher_minha_imagem", "escolher_para_o_mod",
  "esquecer", "esquecer_aceite_de_mods", "esquecer_previa",
  "estado_da_primeira_abertura", "estado_da_sessao",
  "fechar_teste_de_microfone", "guardar_colado",
  "esquecer_senha_guardada", "lembra_senhas", "senha_guardada",
  "ha_ajustes_de_acessibilidade", "icone_do_server", "imagem_da_pessoa",
  "instalar_mod_do_catalogo", "leave_voice_room",
  "lembrar_aparencia_do_servidor", "ler_entrada", "ler_imagem_mod", "limite_da_mensagem",
  "limites_dos_campos", "membros_fora_do_ar", "messages", "meu_retrato",
  "microfone_escolhido",
  "microfones",
  "midia_do_mod", "midia_em_bytes", "mod_request", "modo_de_voz_escolhido",
  "mods_instalados", "open_channel", "pasta_de_downloads",
  "pedaco_do_escolhido", "pedir_quadro_chave", "permissao_de_microfone",
  "plataforma", "prever_anexo", "previa_de_link", "previas_consentidas",
  "reenviar_mensagem", "registrar_da_janela", "regras_de_previa",
  "regras_do_icone_do_server", "remover_mensagem", "salvar_anexo",
  "send_message", "set_muted", "set_talking", "set_total_isolation",
  "set_voice_mode", "set_volume", "snapshot", "soltar_a_entrada", "soltar_escolhido",
  "som_da_tela", "som_do_mod", "tecla_de_falar", "estado_da_tecla_global", "tirar_minha_imagem",
  // O tema da moldura, guardado na origem (2.0.7).
  "tema_da_janela",
  // A notificação do sistema (`notificacao-do-sistema.js`): aqui, a do
  // navegador, pela API `Notification`, com a permissão pedida no gesto.
  "estado_das_notificacoes", "ligar_notificacoes", "notificar_no_sistema",
  "versoes_instaladas", "volumes_locais",
  // O túnel de jogo é do aplicativo: aqui a entrada é recusada pelo nome, a
  // saída não tem o que fechar e a lista é vazia.
  "tunel_entrar", "tunel_sair_do_mod", "tuneis_abertos",
  // `SeeleUI.salvar` é do mesmo poder que o túnel, e do aplicativo como ele.
  "salvar_do_mod",
  // A máquina de jogo é do aplicativo, como o túnel: aqui o pedido é recusado pelo nome.
  "maquina_aceitar", "maquina_recusar", "maquina_desligar", "maquina_revogar", "maquinas_aceitas", "maquinas_sobras",
  // O registro das chamadas é do aplicativo: aqui não há chamada gravada.
  "diagnostico_da_ultima_chamada",
  // O servidor cego (ADR 0076, `cego-web.js`): o convite com a chave, o link
  // dele e o aviso ao dono, pelo chaveiro da sessão, como no app.
  "criar_convite_cego", "link_do_convite_cego", "link_do_navegador_do_convite_cego", "dispensar_aviso_cego",
  // O perfil público (0.19, `perfis.js`): a lista e os dois verbos pelo `.wasm`
  // da sessão; as imagens pelo fluxo bidirecional, como no desktop.
  "perfis", "gravar_perfil", "tirar_imagem_do_perfil", "enviar_imagem_do_perfil",
  "imagem_do_perfil",
  // O selo do perfil (2.0.2): os selos que valem, pelo `.wasm` da sessão, que
  // os confere como o desktop. Publicar e o próprio selo são da conta do app,
  // que a página não tem: `publicar_selo` não manda nada (como o desktop sem
  // conta, que só tiraria um selo que a página nunca pôs) e `meu_selo` diz
  // «sem selo», que é a resposta do desktop sem conta.
  "selos", "publicar_selo", "meu_selo",
  // Os efeitos dos outros (2.0.6, CONFIGURAÇÕES › APARÊNCIA): guardados nesta
  // origem, como as outras preferências do aparelho (a página não tem a
  // conta do app para levá-los aos outros aparelhos).
  "efeitos_dos_outros", "escolher_efeitos_dos_outros",
  // O passo de recorte (1.0.1, `camada-recorte.js`): a imagem escolhida fica
  // nesta página, a prévia vai ao diálogo, e o pedaço volta ao comando que a
  // manda ou guarda. Cancelar a solta.
  "escolher_imagem_para_recortar", "esquecer_imagem_a_recortar",
  // O banner do servidor (protocolo 18): se o servidor o fala, e os bytes dele
  // pelo fluxo de imagem, como os do perfil.
  "fala_o_banner", "banner_do_servidor",
  // O ícone animado do servidor (protocolo 18): os bytes pelo fluxo de imagem,
  // como os do banner.
  "icone_animado_do_servidor",
  // O perfil padrão (0.19, `perfil-padrao.js`): guardado no IndexedDB desta
  // origem, e subido pela sessão da vista como no desktop.
  "perfil_padrao", "gravar_perfil_padrao", "guardar_imagem_do_perfil_padrao",
  "tirar_imagem_do_perfil_padrao", "seguimento_do_perfil_padrao",
  "guardar_seguimento_do_perfil_padrao", "enviar_imagem_do_perfil_padrao"
]);

/**
 * **Mexem na hospedagem local, e não são recusados**: respondem sempre o que
 * o desktop responde a quem não hospeda. A casca os chama sem gesto, e uma
 * recusa ali seria um aviso a cada poucos segundos (`F4/ponte-no-pc.md`).
 * `bancada/ponte-web.cjs` confere cada resposta.
 */
const NEUTROS_DE_QUEM_NAO_HOSPEDA = new Map([
  [
    "estado_da_porta",
    {
      resposta: {
        hospedando: false,
        aberto: false,
        tem_senha: false,
        aceita_convites: false,
        portaria_ligada: false,
        pendentes: 0,
        alcance: "SoRedeLocal",
      },
      motivo: "chamado sem gesto na sessão; é o estado do desktop sem hospedagem (main.rs)",
    },
  ],
  [
    "ler_relatorio_da_migracao_de_perfis",
    { resposta: null, motivo: "o relatório da migração dos perfis é do banco de quem hospeda; o desktop responde nada a quem não hospeda nem tem relatório (main.rs)" },
  ],
  [
    "estou_hospedando",
    { resposta: false, motivo: "a casca pergunta antes de mostrar o que é de quem hospeda" },
  ],
  [
    "conjunto_exigido_agora",
    { resposta: "", motivo: "o desktop responde assim a quem não hospeda (main.rs)" },
  ],
  [
    "gestao_dos_mods",
    { resposta: "fora", motivo: "a gestão de mods pergunta a cada desenho; o navegador não muda o conjunto, nem à distância (main.rs, GestaoDosMods)" },
  ],
  [
    "estado_do_servidor",
    {
      resposta: { hospedando: false, mensagens_desconhecidas: 0, sessoes_com_desconhecidas: 0 },
      motivo: "a P12 da F1: a seção ESTE SERVIDOR pergunta a cada volta, e a janela que não hospeda esconde o número (main.rs)",
    },
  ],
  // A sala viva da F7: `null` e `[]` dizem «não há sala neste lugar», e nunca
  // `Desligada`, que diria que existe uma e que alguém a desligou. A casca
  // esconde a linha da sala com o `null` (`fraseDaSala`).
  [
    "toques_agora",
    { resposta: [], motivo: "o navegador não tem sala; chamado sem gesto na carga (camada-toque.js)" },
  ],
  // As tarefas 19 e 20 da F7: `null` diz «não há servidor no ar», e o bloco do
  // VOLTAR AO MEU SERVIDOR fica escondido.
  [
    "meu_servidor",
    { resposta: null, motivo: "o navegador não hospeda; chamado sem gesto quando a entrada aparece (camada-hospedagem.js)" },
  ],
]);

/**
 * Atendidos que ainda não têm corpo, com a tarefa do plano que os traz (o
 * texto dela, numa constante de uma linha: o `cargo xtask pacote-web` lê as
 * duas). Vazia desde a Tarefa 2.6: a ponte atende todos.
 */
const AINDA_A_FAZER = new Map([
]);

/**
 * **As capacidades que esta plataforma tem** (`compatibilidade.por-plataforma`;
 * a auditoria do `v6.json`, B10): o executor do navegador omite, como já omite
 * por versão, a capacidade cujos comandos a ponte não faz — recusados ou ainda
 * por fazer. Um MOD que subisse aqui via o `SeeleUI.enviar` (a capacidade
 * `volume`) e o seletor (`arquivo`), e só recebia recusa.
 */
const COMANDOS_DE_CADA_CAPACIDADE = Object.freeze({
  volume: Object.freeze(["enviar_imagem_mod", "ler_imagem_mod"]),
  arquivo: Object.freeze(["escolher_para_o_mod", "pedaco_do_escolhido", "soltar_escolhido"]),
});

function capacidadesDaPlataforma(capacidades) {
  const faz = (comando) => !AINDA_A_FAZER.has(comando) && !RECUSAS_NOMEADAS.has(comando);
  return (capacidades ?? []).filter((capacidade) =>
    (COMANDOS_DE_CADA_CAPACIDADE[capacidade] ?? []).every(faz));
}

/**
 * O que o desktop responde sem perguntar a ninguém. **JSON estrito**:
 * `tests/web.rs` o lê e confere cada valor contra o Rust (`main.rs`,
 * `seele_ffi`). O `controles_da_voz` é o do desktop sem sessão e sem ajuste
 * guardado; o ajuste guardado na origem é da 3.3.
 */
const CONSTANTES_DO_DESKTOP = Object.freeze({
  "limite_da_mensagem": 4096,
  "limites_dos_campos": {
    "apelido": 32,
    "nome_de_canal": 48,
    "lugares_da_sala": 250,
    "nome_do_servidor": 64,
    "motivo_do_banimento": 512
  },
  "regras_de_previa": { "limit": 4194304, "types": ["image/png", "image/jpeg", "image/gif", "image/webp"] },
  "regras_do_icone_do_server": { "limite_bytes": 8192, "lado": 256 },
  "apis_de_mod_aceitas": [8, 7, 6],
  "dominios_de_gif": ["tenor.com", "giphy.com", "imgur.com"],
  "controles_da_voz": {
    "supressao": 1,
    "abertura_dbfs": -60,
    "abertura_escolhida": false,
    "abertura_minima_dbfs": -72,
    "abertura_maxima_dbfs": -24
  }
});

// ------------------------------------------------------- a página instalada

/**
 * Se este navegador é o de um iPhone ou iPad. O iPad se apresenta como Mac, e
 * o que o separa de um é a tela de toque.
 */
function eDoIos() {
  const agente = navigator.userAgent ?? "";
  return /iPhone|iPad|iPod/.test(agente) || (/Macintosh/.test(agente) && navigator.maxTouchPoints > 1);
}

/** Se a página já roda instalada, na janela própria. */
function jaEstaInstalada() {
  return navigator.standalone === true || window.matchMedia("(display-mode: standalone)").matches;
}

/**
 * **No iOS, o ícone da tela inicial abre a aba do Safari, e não uma janela
 * própria.** Na janela própria o WebKit encerra a captura do microfone quando
 * a página sai da frente (relatado desde o iOS 15.4, sem conserto); na aba ele
 * segue com a tela bloqueada. Ninguém mediu isto num iPhone com esta página:
 * é a escolha que não piora o que já funciona. No Android a janela própria é
 * o Chrome por baixo, e fica como o manifesto diz.
 */
const MANIFESTO_NA_ABA = "seele-na-aba.webmanifest";
if (eDoIos()) document.querySelector('link[rel="manifest"]')?.setAttribute("href", MANIFESTO_NA_ABA);

// ------------------------------------------------------------------- a casca

/**
 * A casca desta carga: `celular` ou `larga`, **lida uma vez** (§9.2 do spec da
 * F8). Primeiro a escolha guardada no aparelho, se houver e se o
 * armazenamento deixar; senão, o critério: toque, ou menos de 900 px.
 */
function cascaDaCarga() {
  try {
    const escolhida = localStorage.getItem("seele.casca");
    if (escolhida === "celular" || escolhida === "larga") return escolhida;
  } catch {
    // Sem armazenamento (navegação privada, ou bloqueado): vale o critério.
  }
  const toque = window.matchMedia("(pointer: coarse)").matches;
  return toque || innerWidth < 900 ? "celular" : "larga";
}

/** A casca desta carga, ou `null` quando a ponte não está no lugar. */
const CASCA_DA_PONTE = PONTE_NO_LUGAR_DO_TAURI ? cascaDaCarga() : null;

// ------------------------------------------------------------------- a sessão

// ---------------------------------------------- várias sessões (E3, 0.17)
//
// **A página também abre várias sessões ao mesmo tempo** (contrato E3;
// fronteiras.md v2, §7). Cada `connect` soma uma sessão ao registro da ponte,
// com um `SessaoId` que nunca volta; `ver_sessao` troca a que a casca mostra
// (a VISTA) sem derrubar ninguém; e a voz da página é de UMA sessão (o FOCO),
// trocado só por ato (`focar_voz`, ou entrar numa sala de voz).
//
// **O pedido vai à sessão do carimbo.** A casca (`invoke`, em `base.js`) põe
// em todo comando o carimbo da vista no instante do clique. `invocarNaPonte` o
// tira dos argumentos e faz de `sessaoDaPonte.atual` a sessão do carimbo
// durante a parte síncrona do atendimento — que é onde todo corpo daqui pega a
// sessão (`comASessao`, `pelaSessao`). Um carimbo de sessão que já saiu volta
// `NotConnected`; uma geração velha do enlace, `SessaoNaoConfere`.

/** As sessões abertas pela página, pelo `SessaoId`. */
const sessoesDaPonte = new Map();

/** O próximo `SessaoId`: começa em 1 e nunca volta. */
let proximaSessaoDaPonte = 1;

/** A sessão mostrada, e a que tem a voz; 0 é nenhuma. */
let vistaDaPonte = 0;
let focoDaPonte = 0;

/** A maior época de troca de vista já aplicada (`ver_sessao`). */
let epocaAplicadaNaPonte = 0;

/** A sessão do pedido que está sendo atendido agora, ou `null`. */
let sessaoDoPedido = null;

/**
 * A sessão desta página para quem atende: a do pedido em curso, ou a vista.
 * Sem ela, o que pede uma sessão volta com `"NotConnected"`, como no desktop.
 * É também a costura por onde a bancada põe uma sessão de mentira: atribuir
 * soma a sessão ao registro e a põe na vista (e no foco, se ninguém o tem).
 */
const sessaoDaPonte = {
  get atual() {
    return sessaoDoPedido ?? sessoesDaPonte.get(vistaDaPonte) ?? null;
  },
  set atual(sessao) {
    if (!sessao) {
      if (vistaDaPonte) sessoesDaPonte.delete(vistaDaPonte);
      if (focoDaPonte === vistaDaPonte) focoDaPonte = 0;
      vistaDaPonte = [...sessoesDaPonte.keys()].pop() ?? 0;
      return;
    }
    if (!sessao.idDaPonte) sessao.idDaPonte = proximaSessaoDaPonte++;
    sessoesDaPonte.set(sessao.idDaPonte, sessao);
    vistaDaPonte = sessao.idDaPonte;
    // **Conectar só ganha a voz sendo a ÚNICA sessão** (fronteiras §5; o
    // achado do Codex): depois de a sessão com a voz cair, o foco fica vazio,
    // e uma entrada nova ao lado de outras não o toma sozinha.
    if (!focoDaPonte && sessoesDaPonte.size === 1) focoDaPonte = sessao.idDaPonte;
  },
};

/**
 * **A cadeia única do foco de voz**: toda mudança dele — `focar_voz`, entrar
 * numa sala de outra sessão, a sessão com a voz que cai — entra aqui, uma
 * depois da outra. Nenhuma é feita fora dela (o mesmo desenho do registro web
 * do browser-signaling, `criarRegistroDeSessoesWeb`).
 */
let cadeiaDoFoco = Promise.resolve();
function naCadeiaDoFoco(passo) {
  const vez = cadeiaDoFoco.catch(() => {}).then(passo);
  cadeiaDoFoco = vez;
  return vez;
}

/**
 * As despedidas do servidor que NÃO acabam a sessão, e que a casca diz como
 * queda que volta sozinha (`CaiuComMotivo`). A regra do desktop é a do core
 * (`despedida::a_sessao_acabou_aqui`); a única medida na web hoje é o
 * «ficou para trás» (browser-signaling e B).
 */
const DESPEDIDAS_QUE_VOLTAM = new Set(["FellBehind"]);

/** O carimbo de uma sessão da ponte agora. */
function carimboDaPonte(sessao) {
  return { sessao: sessao.idDaPonte, geracao: sessao.geracaoDoEnlace ?? 1 };
}

/** O que mudou nas sessões: o sinal «releia `sessoes()`» (`seele://sessoes`). */
function avisarAsSessoes(sessao, motivo) {
  emitirNaPonte("seele://sessoes", { sessao, motivo });
}

/**
 * As sessões, na forma do `SessaoNaTela` do app (fronteiras.md §6). Uma página
 * nunca hospeda: todo servidor dela é de outra pessoa (`onde: "Outro"`).
 */
function sessoesNaPonte() {
  return [...sessoesDaPonte.values()].map((sessao) => {
    let lido = null;
    try {
      lido = sessao.acabou ? null : sessao.retrato?.();
    } catch {
      lido = null;
    }
    const sala = lido?.sala ?? {};
    const naSala = (sala.voice_rooms ?? []).find((s) => s.occupied_by_us)?.name ?? null;
    return {
      carimbo: carimboDaPonte(sessao),
      endereco: sessao.alvo?.endereco ?? "",
      nome: sala.server || null,
      na_vista: sessao.idDaPonte === vistaDaPonte,
      foco_de_voz: sessao.idDaPonte === focoDaPonte,
      na_sala_de_voz: naSala,
      onde: sessao.onde ?? "Outro",
      // O código da sala pessoal em que a página entrou (ADR 0068), ou `null`
      // num servidor.
      ligacao: sessao.ligacao ?? null,
      enlace: sessao.acabou ? "encerrada" : sessao.voltando ? "reconectando" : "online",
      encerrada: sessao.motivoDoFim ?? null,
      nao_lidas: sessao.idDaPonte === vistaDaPonte ? 0 : sessao.naoLidas ?? 0,
      mudou: sessao.idDaPonte !== vistaDaPonte && Boolean(sessao.mudou),
    };
  });
}

/**
 * **Troca o foco de voz, em ordem**: a sessão que tinha a voz sai da sala dela
 * e a voz da página sai com ela ANTES de a nova ganhar o foco. Nunca duas
 * sessões com voz; e nada aqui é chamado sozinho (só `focar_voz` e entrar numa
 * sala). Responde `{ antes, agora, saiu_da_sala }`.
 */
function focarAVozNaPonte(id, manterOMicrofone = false) {
  return naCadeiaDoFoco(() => trocarOFocoDaPonte(id, manterOMicrofone));
}

/** O corpo da troca, só chamado pela cadeia. */
async function trocarOFocoDaPonte(id, manterOMicrofone = false) {
  const antes = focoDaPonte;
  const nova = id ? sessoesDaPonte.get(id) : null;
  // Uma sessão que saiu ou caiu enquanto a troca esperava a vez não ganha a voz.
  if (id && (!nova || nova.acabou)) throw "NotConnected";
  if (antes === (id || 0)) return { antes: antes || null, agora: antes || null, saiu_da_sala: null };
  focoDaPonte = 0;
  let saiuDaSala = null;
  const velha = sessoesDaPonte.get(antes);
  if (velha && !velha.acabou) {
    try {
      const lido = velha.retrato?.();
      saiuDaSala = (lido?.sala?.voice_rooms ?? []).find((s) => s.occupied_by_us)?.name ?? null;
      if (saiuDaSala) velha.atender("leave_voice_room", {});
    } catch (falha) {
      console.warn("ponte: a sessão que perdeu a voz não saiu da sala:", falha);
    }
  }
  // **O microfone segue o requisito: fora da sala da sessão em foco, sem microfone.** Trocar o foco sozinho (`focar_voz`) deixa a pessoa fora de
  // qualquer sala, e a captura é solta. A única exceção é ENTRAR numa sala de outra sessão (`enter_voice_room`): o `ligar` já abriu o microfone
  // dentro do GESTO dessa sala nova (o iOS só deixa abrir ali), e soltá-lo agora o perderia e pediria o `getUserMedia` outra vez.
  if (manterOMicrofone) sairDaVozMantendoOMicrofone();
  else sairDaVozDaSessao();
  focoDaPonte = id || 0;
  if (id) document.dispatchEvent(new Event("seele:foco-servidor"));
  avisarAsSessoes(id || antes, "foco");
  return { antes: antes || null, agora: id || null, saiu_da_sala: saiuDaSala };
}

/**
 * A geração da sessão desta página: sobe a cada `connect`, como o `revogar`
 * do desktop. O `mod_request` e o `soltar_a_entrada` a conferem, e os eventos
 * de uma geração velha não chegam à casca.
 */
let geracaoDaPonte = 0;

/** Os MODs aceitos no servidor da vista, `{ geracao, mods }`: só o código deles sai (`codigo_do_mod`). */
let modsAceitosDaPonte = null;

/**
 * A identidade de uma lista de MODs, calculada aqui como o
 * `seele_proto::mods::identidade_do_conjunto`: a que o servidor escreve ao lado
 * da lista é palavra dele. O vetor dos dois lados está em
 * `um_mod_so_roda_com_o_aceite_daqui.rs`.
 */
async function identidadeDaListaWeb(mods) {
  const partes = [];
  const tamanho = (n) => {
    const oito = new Uint8Array(8);
    new DataView(oito.buffer).setBigUint64(0, BigInt(n));
    partes.push(oito);
  };
  const bytes = (texto) => new TextEncoder().encode(String(texto));
  const antes = (a, b) => {
    const [x, y] = [bytes(a.id), bytes(b.id)];
    for (let i = 0; i < Math.min(x.length, y.length); i += 1) if (x[i] !== y[i]) return x[i] - y[i];
    return x.length - y.length;
  };
  tamanho(mods.length);
  for (const m of [...mods].sort(antes)) {
    for (const campo of [m.id, m.version, m.hash]) {
      const b = bytes(campo);
      tamanho(b.length);
      partes.push(b);
    }
  }
  const soma = new Uint8Array(await crypto.subtle.digest("SHA-256", await new Blob(partes).arrayBuffer()));
  return Array.from(soma, (b) => b.toString(16).padStart(2, "0")).join("");
}

/** O que o desktop faz sem conexão: `session.connection()?`. */
function comASessao(fazer) {
  const sessao = sessaoDaPonte.atual;
  if (!sessao) return Promise.reject("NotConnected");
  return fazer(sessao);
}

/**
 * Sai de uma sessão desta página (a do pedido, ou a vista), e só dela: as
 * outras continuam. A voz fecha só se era dela; os arquivos guardados, só com
 * a última.
 */
async function sairDaSessaoDaPonte(sessao = sessaoDaPonte.atual) {
  if (!sessao) {
    // Sem sessão nenhuma, o `disconnect` de sempre: solta o que a página
    // guardava e a voz, como antes da multi-sessão.
    if (sessoesDaPonte.size === 0) {
      ALCAS_DA_PONTE.clear();
      fecharAVozDaSessao();
    }
    return null;
  }
  sessao.pedidoDeCaptura = (sessao.pedidoDeCaptura ?? 0) + 1;
  const id = sessao.idDaPonte;
  sessoesDaPonte.delete(id);
  // A ligação que sai sem ter entrado na sala solta o áudio do clique de LIGAR.
  soltarOAudioDaLigacaoDaSessao(id);
  if (vistaDaPonte === id) vistaDaPonte = [...sessoesDaPonte.keys()].pop() ?? 0;
  // O foco, pela cadeia: a saída espera a troca em curso, e a solta depois.
  await naCadeiaDoFoco(() => {
    if (focoDaPonte === id) {
      focoDaPonte = 0;
      fecharAVozDaSessao();
    }
  });
  if (sessoesDaPonte.size === 0) ALCAS_DA_PONTE.clear();
  sessao.nuvem?.fechar();
  sessao.transmissao?.fechar();
  await sessao.encerrar?.();
  avisarAsSessoes(id, "saiu");
  return null;
}

// ------------------------------------------- a entrada pela casca larga

/**
 * **O link colado no SERVIDORES** (`analisar_convite`), só na memória e só até
 * o `connect` que o usa: é o caminho do segredo do convite na casca larga do PC
 * (D-web-3), como a tentativa da identidade o é no celular. O `connect` o
 * entrega à identidade, que o abre e entra; ninguém mais o lê.
 */
let linkColadoDaPonte = null;
// Um convite recebido na URL substitui também o que ficou no diálogo da
// casca larga. Para o mesmo endereço, ele não pode recuperar o token antigo.
document.addEventListener("seele:link-do-navegador", () => {
  linkColadoDaPonte = null;
});

/** A entrada em curso, para o `cancelar_ligacao`. */
const entradaEmCurso = { cancelar: null };

/** As frases dos links que o navegador não abre, pelo erro do `analisar_link`. */
const FRASES_DO_LINK = Object.freeze({
  DominioDescontinuado: "Este link não funciona mais. Peça um novo convite.",
  // Um `seele://` (o link do app) ou o de outra página: o que a pessoa faz é
  // pedir o outro link, e a frase diz só isso (relato do dono, 29/11).
  OutraOrigem: "Este link só abre no app do SEELE. Peça ao dono do servidor o link para navegador.",
  // O navegador fala só a linha atual do servidor: um link de uma antiga
  // chega como `OutraLinha` (`seele_proto::uri::ErroDoNavegador`), e não mais
  // como falta de hashes.
  OutraLinha:
    "Este servidor usa uma versão antiga. Abra o link no app do SEELE.",
  SemFragmento: "O link está incompleto. Copie de novo o link inteiro. (Falta o servidor.)",
  ConsultaForaDoFragmento: "O link está incompleto. Copie de novo o link inteiro. (Link partido.)",
  SemImpressaoDigital: "O link está incompleto. Copie de novo o link inteiro. (Falta a identificação do servidor.)",
  Convite: "O link está incompleto ou foi alterado. Copie de novo o link inteiro.",
});

/** As entradas pela identidade que acabam antes do servidor, com a frase. */
const FRASES_DA_IDENTIDADE = Object.freeze({
  "preparacao-expirada": "A entrada demorou demais. Tente de novo nesta página.",
  "armazenamento-indisponivel": "O navegador não conseguiu salvar sua identidade. Deixe esta página aberta e tente de novo.",
  "link-vencido": "Este link expirou. Peça um novo ao dono do servidor.",
  "convite-vencido": "Este link expirou. Peça um novo ao dono do servidor.",
  "sem-tentativa": "Você começou outra entrada antes desta terminar. Tente de novo.",
  // A portaria de quem hospeda (browser-signaling, 0.17): a batida do navegador
  // fica na fila dele, como a do app.
  "espera-de-admissao":
    "Seu pedido foi enviado. Esta página entra assim que o dono do servidor aprovar.",
  "admissao-recusada": "O dono do servidor recusou esta entrada. Se foi engano, fale com ele por mensagem.",
});

/** O link lido pelo `.wasm` da página, com as regras do produto. */
async function lerOLink(texto) {
  const { instancia } = await carregarOWasmDaPagina();
  return analisadorDoWasm(instancia.exports)(texto);
}

/**
 * O código de um servidor que o `.wasm` leu (`{codigo, convite, sala, versao,
 * desta_linha}`), no formato do comando `ler_entrada` do desktop:
 * `{CodigoDoServidor: {codigo, alvo, token, sala, versao}}`.
 */
function entradaDoCodigoDoServidor(lido) {
  return {
    CodigoDoServidor: {
      codigo: lido.codigo,
      alvo: `#${lido.codigo}`,
      token: lido.convite ?? null,
      sala: lido.sala ?? null,
      versao: lido.versao ?? null,
    },
  };
}

/**
 * O `analisar_convite` do link curto, ou do código do servidor solto (ADR
 * 0069): `null` quando o texto não é nenhum dos dois. O formato é o do comando
 * do desktop (`{alvo, token, versao, para_entrar}`), e a recusa leva a frase do
 * motivo inteiro (`fraseDoCodigoDoServidor`). Um link curto de outra linha é
 * recusado aqui, com a frase do link completo de outra linha: a leitura não o
 * recusa, e a página confere antes de discar.
 */
async function analisarOCodigoDoServidor(texto) {
  const lida = await lerAEntrada(texto);
  if (lida.CodigoDoServidorComErro !== undefined) {
    const frase = fraseDoCodigoDoServidor(lida.CodigoDoServidorComErro);
    return Promise.reject({ RecusaDaPonte: { comando: "analisar_convite", frase } });
  }
  if (lida.CodigoDoServidor === undefined) return null;
  if (lida.CodigoDoServidor.desta_linha === false) {
    return Promise.reject({ RecusaDaPonte: { comando: "analisar_convite", frase: FRASES_DO_LINK.OutraLinha } });
  }
  const { alvo, token, versao } = entradaDoCodigoDoServidor(lida.CodigoDoServidor).CodigoDoServidor;
  linkColadoDaPonte = { texto, alvo, impressao: null };
  return { alvo, token, versao, para_entrar: "Aqui" };
}

/** Quanto se espera o serviço de nomes responder. */
const PRAZO_DO_SERVICO_DE_NOMES_MS = 8_000;

/** A chave pública do serviço de contas desta página (base64url), ou `null`. */
function chaveDoServicoDaPagina() {
  const meta = typeof document === "object" ? document.querySelector('meta[name="seele-chave-do-servico"]') : null;
  const chave = String(meta?.content ?? "").trim();
  return /^[A-Za-z0-9_-]{43}$/.test(chave) ? chave : null;
}

/**
 * **O `resolver_nome` da página** (emenda de 03/12/2026 ao ADR 0069): o mesmo
 * contrato do desktop. Busca `GET /v1/resolver/{nome}` no serviço de contas
 * desta página (o `<meta name="seele-servico-de-contas">`, sem credencial e
 * sem seguir redirecionamento), confere a resposta pelo `.wasm`
 * (`nome_conferir`, a função do app) contra a chave do serviço, e devolve
 * `{nome, codigo, convite_curto}`. A recusa é o nome do motivo, como no
 * desktop (`NomeNaoAchado`, `NomeSemServico`, `NomeLimite`,
 * `NomeNaoConfere`, `NomeSemChave`, `NomeInvalido`), e a frase é da tela.
 */
async function resolverONomeNaPagina(link) {
  const lida = await lerAEntrada(link);
  if (lida?.NomeDoServidor === undefined) throw "NomeInvalido";
  const chave = chaveDoServicoDaPagina();
  if (!chave) throw "NomeSemChave";
  const servico = typeof urlDoServicoDeContas === "function" ? urlDoServicoDeContas() : null;
  if (!servico) throw "NomeSemServico";
  const w = (await carregarOWasmDaPagina()).instancia.exports;
  // Um `.wasm` de antes (em cache) não confere nomes: não se abre o que não
  // se confere.
  if (typeof w.nome_conferir !== "function") throw "NomeSemChave";
  let resposta;
  try {
    resposta = await fetch(`${servico}/v1/resolver/${encodeURIComponent(lida.NomeDoServidor.nome)}`, {
      headers: { accept: "application/json" },
      credentials: "omit",
      redirect: "error",
      signal: AbortSignal.timeout(PRAZO_DO_SERVICO_DE_NOMES_MS),
    });
  } catch {
    throw "NomeSemServico";
  }
  if (resposta.status === 404) throw "NomeNaoAchado";
  if (resposta.status === 429) throw "NomeLimite";
  if (!resposta.ok) throw "NomeSemServico";
  let corpo;
  try {
    corpo = await resposta.json();
  } catch {
    throw "NomeSemServico";
  }
  const pedido = JSON.stringify({ link, chave, resposta: corpo });
  const bytes = new TextEncoder().encode(pedido);
  const p = w.alocar(bytes.length);
  new Uint8Array(w.memory.buffer).set(bytes, p);
  try {
    w.nome_conferir(p, bytes.length);
  } finally {
    w.liberar(p, bytes.length);
  }
  const conferido = JSON.parse(new TextDecoder().decode(new Uint8Array(w.memory.buffer, w.saida_ptr(), w.saida_len()).slice()));
  if (conferido.erro) throw conferido.erro;
  return { nome: conferido.nome, codigo: conferido.codigo, convite_curto: conferido.convite_curto };
}

/**
 * O que um texto colado é, pela função do desktop dentro do `.wasm` da página
 * (`seele_web::entrada_lida`): `{Endereco}`, `{Convite}`, `{Codigo}`,
 * `"CodigoComErro"`, `{CodigoDoServidor}` ou `{CodigoDoServidorComErro}`.
 */
async function lerAEntrada(texto) {
  const w = (await carregarOWasmDaPagina()).instancia.exports;
  const bytes = new TextEncoder().encode(texto);
  const p = w.alocar(bytes.length);
  new Uint8Array(w.memory.buffer).set(bytes, p);
  try {
    w.entrada_ler(p, bytes.length);
  } finally {
    w.liberar(p, bytes.length);
  }
  return JSON.parse(new TextDecoder().decode(new Uint8Array(w.memory.buffer, w.saida_ptr(), w.saida_len()).slice()));
}

/**
 * **O `connect` da casca larga**: um endereço em texto, como o desktop o
 * recebe. A chave e os hashes estão com a identidade: o link colado que ainda
 * espera, a tentativa que ela tem aberta (a volta depois do aceite de MODs, ou
 * de uma falha de rede, ou da senha recusada), ou um servidor deste aparelho.
 * Um endereço que ela não conhece não traz a chave que confere quem atendeu, e
 * é recusado. A frase separa dois casos: o link deste endereço já esteve
 * aberto nesta página e a tentativa acabou (`RECUSA_DO_LINK_QUE_SE_FOI`), ou
 * nunca houve link (`RECUSA_ENDERECO_SOZINHO`).
 */
async function entrarPeloEndereco({ server, nickname, joinSecret, lembrarSenha } = {}) {
  // **Uma pessoa, e não um servidor** (ADR 0068): `@CÓDIGO` entra na sala
  // pessoal de quem tem o app, como convidada. O alvo e o vocabulário da falha
  // são da identidade pessoal (`identidade-web.js`).
  if (typeof server === "string" && server.startsWith("@")) {
    const alvo = await alvoDaSalaPessoalWeb(server);
    const apelido = (nickname ?? "").trim() || guardadoNaOrigem(CHAVES_DA_ORIGEM.apelido) || "pessoa";
    return abrirASessaoPelaPonte({ alvo, nickname: apelido })
      .then((entrada) => {
        // O áudio aberto no clique de LIGAR para este alvo passa a ser desta sessão.
        vincularOAudioDaLigacao(server, entrada?.carimbo?.sessao);
        return entrada;
      })
      .catch((erro) => Promise.reject(motivoDaLigacaoPeloCodigoWeb(erro, alvo.codigo)));
  }
  const identidade = await identidadeDaPagina();
  if (identidade.ler()?.estado === "armazenamento-indisponivel") await identidade.reler();
  const apelido = (nickname ?? "").trim() || guardadoNaOrigem(CHAVES_DA_ORIGEM.apelido) || "pessoa";
  let resultado;
  if (linkColadoDaPonte?.alvo === server) {
    const { texto } = linkColadoDaPonte;
    linkColadoDaPonte = null;
    await identidade.abrir(texto);
    resultado = await identidade.entrar(apelido);
  } else if (identidade.ler()?.endereco === server) {
    // **A senha do servidor, digitada depois da recusa** (1.1.1): a casca
    // larga a manda no `joinSecret`, como o desktop, e ela só é senha quando a
    // tentativa aberta acabou de ter a credencial recusada. Fora disso o
    // `joinSecret` é o convite, que a identidade já tem.
    resultado = await identidade.entrar(apelido, identidade.ler().credencialRecusada ? joinSecret ?? null : null, lembrarSenha === true);
  } else {
    const conhecido = (await identidade.conhecidos()).find((servidor) => servidor.endereco === server);
    // **O `#CÓDIGO` de um servidor** (ADR 0069) que esta página ainda não
    // guardou, vindo do diálogo ou da lista: o código basta para entrar, e a
    // identidade abre a tentativa por ele, sem convite.
    if (!conhecido && typeof server === "string" && server.startsWith("#")) {
      const doCodigo = await lerAEntrada(server.slice(1));
      if (doCodigo.CodigoDoServidor !== undefined) {
        await identidade.abrir(server.slice(1));
        resultado = await identidade.entrar(apelido);
      }
    }
    if (resultado) {
      // Entrou (ou não) pelo código: o desfecho é lido abaixo, como os outros.
    } else if (!conhecido) {
      const frase = identidade.jaAbriuOLinkDe?.(server) ? RECUSA_DO_LINK_QUE_SE_FOI : RECUSA_ENDERECO_SOZINHO;
      return Promise.reject({ RecusaDaPonte: { comando: "connect", frase } });
    } else {
      resultado = await identidade.entrarNoConhecido(conhecido.impressao, apelido);
    }
  }
  if (resultado.ok) return resultado.resposta;
  // **A recusa da credencial diz se a entrada levou segredo** (2.0.7), ao lado
  // do erro, como a `FalhaDaEntrada` do desktop leva a trilha: quem decide o
  // segredo na página é a identidade, e não o `joinSecret` que a casca larga
  // passou. O `conectar` lê o erro em `error` e o sim ou não em `levou_segredo`.
  if (resultado.motivo !== undefined && typeof resultado.levouSegredo === "boolean") {
    return Promise.reject({ error: resultado.motivo, levou_segredo: resultado.levouSegredo, porta: resultado.porta ?? null });
  }
  if (resultado.motivo !== undefined) return Promise.reject(resultado.motivo);
  // A recusa do servidor com nome conhecido (`Banned`, `ServerFull`…) sai como
  // a do desktop, e `fraseDeErro` escreve a frase de `MOTIVOS` para ela.
  if (resultado.erro === "recusado" && typeof resultado.razao === "string"
    && typeof MOTIVOS !== "undefined" && Object.hasOwn(MOTIVOS, resultado.razao)) {
    return Promise.reject({ Refused: { reason: resultado.razao } });
  }
  // Um desfecho sem frase não vai cru para a tela: a frase para gente vem
  // primeiro, e o nome que a identidade deu fica entre parênteses, para quem relata.
  const frase = FRASES_DA_IDENTIDADE[resultado.erro]
    ?? `Não deu para entrar, e o SEELE não sabe dizer por quê. Tente de novo. (Detalhe: ${resultado.razao ?? resultado.erro}.)`;
  return Promise.reject({ RecusaDaPonte: { comando: "connect", frase } });
}

/**
 * A impressão do servidor de um endereço: o da sessão aberta, o do link colado,
 * ou um deste aparelho. Os aceites de MODs são guardados por ela, e a casca do
 * desktop pergunta pelo endereço.
 */
async function impressaoDoEndereco(alvo) {
  const sessao = sessaoDaPonte.atual;
  if (sessao?.alvo?.endereco === alvo) return sessao.alvo.impressao;
  if (linkColadoDaPonte?.alvo === alvo) return linkColadoDaPonte.impressao;
  try {
    const identidade = await identidadeDaPagina();
    // **A tentativa aberta** (revisão do B2): a primeira entrada pelo código
    // (`#CÓDIGO`) que o servidor recusou depois do enlace (os MODs a aceitar)
    // já sabe a impressão que o código conferiu, e o aceite vai por ela.
    const aberta = identidade.ler();
    if (aberta?.endereco === alvo && aberta.impressao) return aberta.impressao;
    return (await identidade.conhecidos()).find((servidor) => servidor.endereco === alvo)?.impressao ?? null;
  } catch {
    return null;
  }
}

/** A fonte da tela no navegador: quem escolhe é o seletor dele. */
const FONTE_DO_NAVEGADOR = "a tela ou a janela que o navegador oferecer";

/** A captura que o navegador não deu (a pessoa fechou o seletor, ou a permissão está negada). */
const RECUSA_DA_CAPTURA = "O navegador não liberou a tela. Escolha uma tela ou janela na lista dele.";

/**
 * Um endereço digitado ou colado que nunca veio de um link nesta página: sem o
 * link não há a chave do servidor, e no navegador se entra por ele. Era «um
 * endereço sozinho não traz a chave que confere quem atendeu», e o dono, que
 * criou o produto, não entendeu (relato de 29/11): a frase diz o que fazer.
 */
const RECUSA_ENDERECO_SOZINHO =
  "Para entrar pelo navegador, abra o link que o dono do servidor mandou: só o endereço não basta.";

/**
 * O link deste endereço esteve aberto nesta página, e a tentativa acabou (o
 * link venceu, quem hospeda recusou, a conexão segura não se verificou, ou a
 * pessoa desistiu dele): o que falta é abri-lo de novo.
 */
const RECUSA_DO_LINK_QUE_SE_FOI =
  "Este link não funciona mais: abra de novo o link que você recebeu ou peça um novo ao dono do servidor.";

/**
 * **O `connect` do navegador**: o alvo que a identidade montou
 * (`identidade-web.js`), e a sessão pela WebTransport (`sessao-web.js`).
 * Resolve com a `Entrada` do desktop (`{snapshot, veredito, geracao,
 * origem_da_impressao, a_lista_guardou}`) e rejeita com o `ConnectionError`
 * dele, nu: é o que o `desfecho` da identidade lê.
 */
async function abrirASessaoPelaPonte({ alvo, nickname, joinSecret, lembrarSenha, server, preparacao } = {}) {
  if (!alvo || typeof alvo !== "object" || !alvo.chave) {
    if (typeof server === "string") return entrarPeloEndereco({ server, nickname, joinSecret, lembrarSenha });
    return Promise.reject({ RecusaDaPonte: { comando: "connect", frase: RECUSA_ENDERECO_SOZINHO } });
  }
  // **Várias sessões** (E3): uma entrada nova soma, e não recusa. Só duas
  // entradas no MESMO servidor ao mesmo tempo são recusadas, como no desktop.
  // **O mesmo servidor pelos dois caminhos** (ADR 0069; revisão do B2): pela
  // impressão quando os dois a sabem; e, quando um é o código de um servidor
  // que ainda não disse a impressão, pela conta do código contra a impressão
  // do outro (`codigo_do_servidor_confere`, no `.wasm`). Sem impressão nem
  // código, pelo endereço.
  const conferir = alvo.codigoDoServidor ? conferidorDoWasm((await carregarOWasmDaPagina()).instancia.exports) : null;
  const mesmoServidor = (outro) => {
    if (!outro) return false;
    if (outro.impressao && alvo.impressao) return outro.impressao === alvo.impressao;
    const codigo = alvo.codigoDoServidor ?? outro.codigoDoServidor;
    const impressao = alvo.impressao ?? outro.impressao;
    if (codigo && impressao && conferir) return conferir(codigo, impressao);
    return (outro.impressao ?? outro.endereco) === (alvo.impressao ?? alvo.endereco);
  };
  if ([...sessoesDaPonte.values()].some((s) => !s.acabou && mesmoServidor(s.alvo))) {
    // (Uma ligação pelo código registra `@CÓDIGO` como a impressão do alvo.)
    return Promise.reject("AlreadyConnected");
  }
  geracaoDaPonte += 1;
  const geracao = geracaoDaPonte;
  // O `SessaoId` nasce na tentativa: os eventos da chegada já saem com ele.
  const id = proximaSessaoDaPonte++;
  const tentativa = { idDaPonte: id };
  /** Esta sessão ainda é do registro (ou ainda está entrando). */
  const valeAinda = () => !sessoesDaPonte.has(id) ? tentativa.entrando !== false : true;
  tentativa.entrando = true;
  /** O evento carimbado, e as marcas da placa quando a sessão está ao fundo. */
  const emitirDaSessao = (evento) => {
    const aberta = sessoesDaPonte.get(id);
    if (aberta && vistaDaPonte !== id) {
      aberta.mudou = true;
      if (evento === "MessagesChanged") aberta.naoLidas = (aberta.naoLidas ?? 0) + 1;
    }
    emitirNaPonte("seele://event", {
      sessao: id, geracao: aberta?.geracaoDoEnlace ?? 1, vista: vistaDaPonte === id, evento,
    });
    if (aberta && vistaDaPonte !== id) avisarAsSessoes(id, evento === "MessagesChanged" ? "mensagens" : "aviso");
  };
  const controle = new AbortController();
  const cancelamento = { cancelada: false, aoCancelar: null };
  const cancelar = () => {
    cancelamento.cancelada = true;
    controle.abort(preparacao?.sinal?.reason ?? "Cancelada");
    cancelamento.aoCancelar?.();
  };
  // Instalado antes do WASM: cancelar durante a preparação também vale.
  entradaEmCurso.cancelar = cancelar;
  preparacao?.sinal?.addEventListener("abort", cancelar, { once: true });
  if (preparacao?.sinal?.aborted) cancelar();
  const preparo = { sinal: controle.signal, ate: preparacao?.ate ?? Date.now() + PRAZO_DA_PREPARACAO_DA_ENTRADA_MS };
  let wasm;
  let sessao;
  try {
    wasm = await esperarEtapaDaEntrada(async () => typeof instanciarOWasmDaSessao === "function"
      ? instanciarOWasmDaSessao()
      : (await carregarOWasmDaPagina()).instancia.exports, preparo);
    sessao = await abrirASessaoDoNavegador({
      wasm,
      alvo,
      cancelamento,
      preparacao: preparo,
      apelido: nickname ?? "",
      convite: joinSecret ?? null,
      aceito: aceiteDeModsGuardado(alvo.impressao),
      // A voz só sai e só toca na sessão com o foco (o portão do transporte).
      podeUsarAVoz: () => focoDaPonte === id,
      emitir: (evento) => {
        if (!valeAinda()) return;
        if (evento && evento.ScreenClosed && focoDaPonte === id) vozDaPonte.atual?.esquecerOSomDaTela(evento.ScreenClosed.screen);
        emitirDaSessao(evento);
      },
      aoAcabar: (motivo) => {
        // Os arquivos escolhidos para os MODs saem com a sessão, como no
        // desktop, acabe ela por quem acabar.
        soltarOsEscolhidosDa(geracao).catch(() => {});
        // A ligação que acaba (o outro lado encerrou, a conexão caiu) antes de
        // a pessoa entrar na sala solta o áudio do clique de LIGAR.
        soltarOAudioDaLigacaoDaSessao(id);
        // A chave do grupo some com a sessão (ADR 0076: nunca vai a disco).
        sessao?.cego?.fechar();
        const aberta = sessoesDaPonte.get(id);
        if (!aberta) return;
        aberta.motivoDoFim = motivo ?? aberta.motivoDoFim ?? "LinkLost";
        aberta.nuvem?.fechar();
        aberta.transmissao?.fechar();
        // A voz fecha só se era desta; o foco fica vazio, e ninguém o ganha
        // sozinho (fronteiras §5). **Pela mesma cadeia do foco** (achado do
        // Codex): solto fora dela, um `focar_voz` em curso podia dar a voz a
        // esta sessão já caída, ou ser desfeito por ela.
        naCadeiaDoFoco(() => {
          if (focoDaPonte === id) {
            focoDaPonte = 0;
            fecharAVozDaSessao();
            avisarAsSessoes(id, "foco");
          }
        }).catch(() => {});
        avisarAsSessoes(id, "encerrada");
      },
    });
    if (controle.signal.aborted) {
      if (sessao.abortar) sessao.abortar(); else sessao.encerrar();
      throw controle.signal.reason ?? "Cancelada";
    }
  } finally {
    preparacao?.sinal?.removeEventListener("abort", cancelar);
    if (entradaEmCurso.cancelar === cancelar) entradaEmCurso.cancelar = null;
    tentativa.entrando = false;
  }
  sessao.idDaPonte = id;
  sessao.geracao = geracao;
  // **O chaveiro do servidor cego** (ADR 0076), um por sessão: o envelope do
  // registro, o segredo do convite com a chave (que vai só a ele), e se o
  // servidor já se disse cego. O servidor que se diz cego fica lembrado.
  sessao.cego = typeof criarOCegoDaSessao === "function"
    ? criarOCegoDaSessao({
      sessao,
      envelope: alvo.envelope ?? null,
      // A identidade desta entrada: assina os registros da lista de quem tem
      // a chave (o 17).
      chave: alvo.chave ?? null,
      segredoCego: preparacao?.segredoCego ?? null,
      esperado: Boolean(alvo.cego),
      emitir: (evento) => emitirSeAberta(evento),
      aoSaberCego: () => {
        const impressao = sessao.alvo?.impressao;
        if (impressao) identidadeDaPagina().then((identidade) => identidade.lembrarAAparencia(impressao, { cego: true })).catch(() => {});
      },
    })
    : null;
  // O servidor de um código: a impressão que o código conferiu passa a ser a
  // do alvo, para os aceites de MODs e o «já estou neste servidor».
  sessao.alvo = alvo.codigoDoServidor && sessao.impressaoDeQuemAtendeu && !alvo.impressao
    ? { ...alvo, impressao: sessao.impressaoDeQuemAtendeu }
    : alvo;
  // Uma ligação pelo código (ADR 0068): a vista é a da ligação, e a chave de
  // quem atendeu fica fixada para a próxima.
  if (alvo.codigo) {
    sessao.ligacao = alvo.codigo;
    if (sessao.chaveDeQuemAtendeu) void fixarQuemAtendeuPeloCodigoWeb(alvo.codigo, sessao.chaveDeQuemAtendeu);
  }
  sessao.snapshot = () => retratoDaSessao(sessao);
  const emitirSeAberta = (evento) => {
    if (sessoesDaPonte.has(id)) emitirDaSessao(evento);
  };
  // **A voz e a tela pela nuvem** (N7, ADR 0075): uma por sessão. A voz que
  // ela leva e traz é a da página, e só na sessão com o foco, como hoje.
  sessao.nuvem = criarANuvemDaPagina({
    sessao,
    voz: () => (focoDaPonte === id && vozDaSessao.dentro ? vozDaPonte.atual : null),
    transmissao: () => sessao.transmissao,
    emitir: (evento) => {
      if (evento && evento.ScreenClosed && focoDaPonte === id) vozDaPonte.atual?.esquecerOSomDaTela(evento.ScreenClosed.screen);
      emitirSeAberta(evento);
    },
  });
  sessao.transmissao = criarATransmissaoDoNavegador({
    sessao,
    wasm,
    eu: () => sessao.retrato()?.sala?.me ?? null,
    emitir: emitirSeAberta,
    nuvem: () => sessao.nuvem,
    cego: () => sessao.cego,
  });
  // A voz da página segue a sala confirmada só na sessão com o foco: as
  // outras ficam no texto, na presença e na tela, sem som.
  sessao.aoDobrar = (mensagem) => {
    sessao.cego?.aoDobrar(mensagem);
    if (focoDaPonte === id) conferirAVozDaSessao(sessao);
    sessao.nuvem?.aoDobrar(mensagem);
    sessao.transmissao.aoDobrar(mensagem);
    // **A despedida recuperável, dita à casca** como o desktop a diz (o
    // `CaiuComMotivo` do ffi do B, carimbado pela geração que caiu): a
    // conexão volta sozinha, sem tela de fim. Pelo quadro ou pelo código de
    // fechamento, o `sessao-web.js` dobra os dois num `Disconnecting` só; uma
    // vez por geração do enlace.
    const motivo = mensagem?.Disconnecting?.reason;
    if (DESPEDIDAS_QUE_VOLTAM.has(motivo) && sessao.caiuNaGeracao !== sessao.geracaoDoEnlace) {
      sessao.caiuNaGeracao = sessao.geracaoDoEnlace;
      emitirDaSessao({ CaiuComMotivo: { reason: motivo } });
    }
  };
  // O selo da chave que chegou no aperto, antes de haver quem ouvisse.
  for (const mensagem of sessao.tomarAsCegasDeAntes?.() ?? []) sessao.cego?.aoDobrar(mensagem);
  sessao.aCadaVolta = () => {
    seguirOsVolumes().catch((falha) => console.warn("volumes na mistura:", falha));
    sessao.nuvem?.aCadaVolta();
    // A recepção é medida na mistura, que toca só a sessão da voz: é ela que
    // pede, a cada volta, e é ela que relata (`aRecepcaoMediu`).
    if (vozDaSessao.dentro && aSessaoDaVoz() === sessao) {
      vozDaPonte.atual?.pedirARecepcao();
      olharOsTropecosDaVoz();
    }
  };
  // O que a voz desta página mede do que ouve: zero fora da sala de voz, e
  // nas sessões sem a voz (E3).
  sessao.medidas = () =>
    vozDaSessao.dentro && aSessaoDaVoz() === sessao
      ? { jitterMs: vozDaSessao.recepcao.jitterMs, perda: vozDaSessao.recepcao.perda }
      : { jitterMs: 0, perda: 0 };
  // **A queda e a volta**, como no desktop: a voz fica de pé na bateria (os
  // datagramas não saem, e ela segue no transporte novo), a tela que estava no
  // ar fecha com o transporte, e a volta repete o mudo e o isolamento. A sala
  // que o servidor não resgatou fecha e abre de novo pelo `aoDobrar`, e um
  // número de voz novo faz a voz entrar com ele (`conferirAVozDaSessao`).
  sessao.escolhas = () => ({ mudo: vozDaSessao.mudo, isolado: vozDaSessao.isolado });
  // A nuvem é da conexão: cai com ela, e a volta a pede de novo.
  sessao.aoCair = () => {
    sessao.nuvem?.fechar();
    sessao.transmissao.fechar();
  };
  sessao.aoVoltar = () => {
    if (focoDaPonte === id) conferirAVozDaSessao(sessao);
    sessao.nuvem?.iniciar();
  };
  // O som da tela vai à mistura; a tela que fecha leva o dela.
  sessao.aoSomDaTela = (tela, opus) => {
    if (vozDaSessao.dentro && focoDaPonte === id) vozDaPonte.atual?.somDaTela(tela, Uint8Array.from(opus));
  };
  // No registro, na vista, e com o foco só se ninguém o tem (o caso de uma
  // sessão só, que é a página de antes): conectar nunca toma a voz de outra.
  sessaoDaPonte.atual = sessao;
  avisarAsSessoes(id, "entrou");
  // O retrato guardado sobe com a entrada, como no `connect` do desktop.
  const retrato = bytesDoDataUri(guardadoNaOrigem(CHAVES_DA_ORIGEM.retrato));
  if (retrato) sessao.atender("minha_imagem", { icone: Array.from(retrato) });
  aVozDaPonte().catch((falha) => console.warn("ponte: a voz da página não carregou:", falha));
  sessao.nuvem?.iniciar();
  return {
    // A `Entrada` do app (fronteiras §2): o carimbo da sessão nova, e a época
    // da vista, que os MODs conferem como `geracao`.
    carimbo: carimboDaPonte(sessao),
    vista: geracao,
    snapshot: sessao.snapshot(),
    veredito: alvo.conhecido ? "Known" : { FirstContactVerified: { fingerprint: sessao.impressaoDeQuemAtendeu ?? alvo.impressao } },
    geracao,
    origem_da_impressao: alvo.conhecido ? "Lista" : "Link",
    a_lista_guardou: false,
  };
}

/**
 * **O retrato do desktop**: o que sai do `Room` vem do `.wasm` (a sala, os
 * contados e a telemetria que a ligação mede), e o que esta ponta mede (o
 * enlace, a voz) vem daqui. Os campos são os do `Snapshot`, e cada um tem um
 * lado (`MEDIDOS_POR_CADA_PONTA`, em `dois_produtores_de_snapshot.rs`).
 */
function retratoDaSessao(sessao) {
  // A voz da página é da sessão com o foco. As outras não medem nada dela:
  // nem nível, nem fala, nem abertura (E3; fronteiras §5).
  const comAVoz = !focoDaPonte || focoDaPonte === sessao.idDaPonte;
  const lido = sessao.retrato(comAVoz ? vozDaPonte.atual?.quemFala?.() : null);
  if (!lido) throw "NotConnected";
  const voz = comAVoz
    ? vozDaSessao
    : { ...vozDaSessao, bitrate: 0, nivel: 0, recusados: 0, falando: false, abertura: "fora_de_sala", falhaLocal: false };
  return {
    // O carimbo junto, achatado, como o `RetratoNaSessao` do app.
    carimbo: sessao.idDaPonte ? carimboDaPonte(sessao) : undefined,
    // O número que a ligação negociou, como o `protocolo` do app: a tela não
    // oferece editar, desbanir nem a lista de banidos a um servidor que não
    // os conhece.
    protocolo: lido.protocolo ?? 0,
    caminho: null,
    link: sessao.enlace(),
    // A WebTransport só abre com um dos hashes que o link trouxe: quem atendeu
    // foi conferido.
    link_state: "Verified",
    ...lido.sala,
    ...lido.contados,
    telemetry: {
      ...lido.telemetria,
      bitrate_bps: voz.bitrate,
      input_level: voz.nivel,
      // O que a voz desta página estraga do que chegou (`olharOsTropecosDaVoz`): a máquina, e não a rede.
      local_fault: voz.dentro === true && voz.falhaLocal === true,
      frames_refused: voz.recusados,
      microfone_entrega_silencio_digital: false,
      cancelamento_de_eco_desligado: voz.semEco === true && voz.abertura === "aberto",
    },
    muted: voz.mudo,
    total_isolation: voz.isolado,
    speaking: voz.falando,
    voice_mode: modoDeVozGuardado(),
    audio_available: audioDisponivel(),
    abertura_do_audio: voz.abertura,
    capture: null,
    playback: null,
    aparelho: "funcionando",
    trocas_de_aparelho: 0,
  };
}

/**
 * Um comando que o `.wasm` responde sem sessão (a busca, que é da página):
 * pela ligação da página, aberta ou não.
 */
function pelaPagina(comando) {
  return async (args) => {
    const { instancia } = await carregarOWasmDaPagina();
    const lido = fronteiraDaLigacao(instancia.exports).atender(comando, args);
    return lido.codigo === 0 ? lido.resposta : Promise.reject(lido.erro);
  };
}

/**
 * Um comando da sessão pelo `.wasm` (`seele_web::comandos`), sempre numa
 * promessa: o `.wasm` responde na hora, e quem chama encadeia como no `invoke`.
 */
/** O mesmo, numa sessão já escolhida: para depois de uma espera (E3). */
function pelaSessaoDe(sessao, comando) {
  return async (args) => {
    const feito = sessao.atender(comando, args);
    if (!feito) return Promise.reject({ ComandoDesconhecido: { comando } });
    return "erro" in feito ? Promise.reject(feito.erro) : feito.resposta;
  };
}

/**
 * **Um envio que, num servidor cego, sai cifrado** (ADR 0076): o chaveiro da
 * sessão cifra o corpo e o `.wasm` leva o `cifrado` ao fio, guardando o claro
 * só na pendente. Sem a chave, o envio é recusado (`AindaSemAChave`), e o claro não
 * sai.
 */
function pelaSessaoComCifra(comando) {
  return (args = {}) =>
    comASessao(async (sessao) => {
      const cego = sessao.cego?.ativo() ? sessao.cego : null;
      const cifrado = cego ? cego.cifradoDoComando(comando, args) : null;
      const resposta = await pelaSessaoDe(sessao, comando)(cifrado ? { ...args, cifrado } : args);
      if (cego && comando === "send_message") cego.lembrarOEnvio(resposta, args);
      return resposta;
    });
}

/**
 * Um comando que vale para a página inteira (o mudo, o isolamento): a sessão
 * do pedido responde, e as outras abertas ficam sabendo. Uma que recusa não
 * desfaz o que as outras já fizeram, como o `em_todas` do desktop.
 */
function emTodasAsSessoesDaPonte(daVez, comando, args) {
  for (const outra of sessoesDaPonte.values()) {
    if (outra === daVez || outra.acabou) continue;
    try {
      outra.atender(comando, args);
    } catch (falha) {
      console.warn(`ponte: ${comando} não chegou a uma das sessões:`, falha);
    }
  }
  return pelaSessaoDe(daVez, comando)(args);
}

/** Põe numa sessão o mudo e o isolamento da página, se ela estiver diferente. */
function acertarAsEscolhasDaSessao(sessao) {
  try {
    const lido = sessao.retrato?.();
    const sala = lido?.sala ?? {};
    if (Boolean(sala.muted) !== vozDaSessao.mudo) sessao.atender("set_muted", { on: vozDaSessao.mudo });
    if (Boolean(sala.total_isolation) !== vozDaSessao.isolado) {
      sessao.atender("set_total_isolation", { on: vozDaSessao.isolado });
    }
  } catch (falha) {
    console.warn("ponte: o mudo da página não chegou à sessão que ganhou a voz:", falha);
  }
}

function pelaSessao(comando) {
  return (args) =>
    comASessao(async (sessao) => {
      const feito = sessao.atender(comando, args);
      if (!feito) return Promise.reject({ ComandoDesconhecido: { comando } });
      return "erro" in feito ? Promise.reject(feito.erro) : feito.resposta;
    });
}

// ------------------------------------------------------------ a voz na sessão

/**
 * A voz da sessão: as escolhas desta página (o mudo e o isolamento valem
 * fora da sala, como no desktop) e o que a voz aberta mede.
 */
const vozDaSessao = {
  mudo: false,
  isolado: false,
  tecla: false,
  dentro: false,
  /** O número da voz com que ela entrou: a volta traz outro. */
  numero: null,
  ligando: null,
  /** A abertura guardada em `ligando` falhou: a próxima entrada tenta outra. */
  aberturaFalhou: false,
  /** O que a abertura dizia antes de o sistema pausar o som (`som_pausado`). */
  aberturaAntesDaPausa: null,
  /**
   * O PEDIDO mais novo de entrar ou sair da sala (cada ENTRAR e cada SAIR toma um número). Uma resposta (a rejeição de uma entrada, a resposta de um
   * sair) só age sobre a captura se o pedido dela ainda é o mais novo: a resposta velha de um pedido não solta nem desliga a captura de um pedido novo.
   */
  pedido: 0,
  /**
   * Um `enter_voice_room` em voo (o número do pedido dele), ou `0`. Enquanto ele
   * anda, a sala ainda não é nem desejada: a abertura que ele acabou de fazer
   * no gesto não é solta por um retrato que chega no meio.
   */
  pedindoSala: 0,
  /**
   * Quantas vezes a voz abriu ou fechou. O que uma abertura deixou pendente (os
   * callbacks de `conferirAVozDaSessao`) só vale se o número que ela viu é o de
   * agora: uma abertura velha que termina depois de outra nascer não escreve o
   * estado da nova. O erro da abertura VIGENTE continua escrevendo o dele.
   */
  geracao: 0,
  abertura: "fora_de_sala",
  falando: false,
  /**
   * **A recepção desta página**: o jitter e a perda da voz que ela ouve, que o
   * `.wasm` do worklet mede nos buffers de jitter (o evento `recepcao` da
   * `voz-web.js`). Antes disto a página dizia zero nos dois, e o sinal dela
   * refletia só o atraso.
   *
   * - `jitterMs` e `perda` vão ao retrato e ao sinal desta ponta, pela volta
   *   da medida (`sessao.medidas`, no `ligacao_medir`). Sem fonte nenhuma o
   *   jitter fica no último medido, como no desktop, e a perda volta a zero;
   * - `relatos` conta os `RelatoDeRecepcao` que saíram para o servidor, e
   *   `ultimoRelato` é o último: o `.wasm` do worklet decide a vez (uma por
   *   segundo, e só com medida), e o da sessão decide se o servidor o ouve (o
   *   protocolo 13).
   */
  recepcao: { jitterMs: 0, perda: 0, relatos: 0, ultimoRelato: null },
  /**
   * **Esta página está estragando a voz que chegou, agora** (`olharOsTropecosDaVoz`): é o `local_fault` do retrato, que o rodapé diz como
   * «ÁUDIO LOCAL FALHANDO». `tropecos` é a régua: o total que a voz contava na última olhada, até quando o aviso fica aceso, e em que
   * abertura da voz ela foi posta.
   */
  falhaLocal: false,
  tropecos: { visto: 0, ate: 0, geracao: null },
  /** Se o microfone desta abertura só abriu sem o cancelamento de eco (`semEcoPorque` do motor). */
  semEco: false,
  /** O volume (0 a 4) e o mudo do som da tela, como o desktop os guarda. */
  volumeDaTela: 1,
  telaCalada: false,
  nivel: 0,
  bitrate: 0,
  recusados: 0,
};

/** O byte do modo para o `voz_modo` do `.wasm`. */
const BYTE_DO_MODO = Object.freeze({ PushToTalk: 0, VoiceActivated: 1, Open: 2 });

/**
 * **Liga o áudio dentro do gesto** de quem pediu a sala: o `AudioContext` e o
 * `play()` do iOS só valem ali. A voz da página já nasceu com a sessão, então
 * nada espera antes do `ligar`. O gesto é o ENTRAR numa sala, ou, numa ligação
 * pessoal, o clique de LIGAR (`abrirOAudioDaLigacaoNoGesto`): a entrada na sala
 * da ligação vem sozinha depois do atendimento, e reaproveita esta abertura.
 */
function ligarOAudioNoGesto() {
  // Uma abertura de pé, ou a caminho, não se repete. A que **falhou** dá lugar
  // a outra: é assim que sair e entrar de novo tenta de novo.
  if (vozDaSessao.ligando && !vozDaSessao.aberturaFalhou) return;
  vozDaSessao.geracao += 1;
  vozDaSessao.aberturaFalhou = false;
  const pedido = { microfone: guardadoNaOrigem(CHAVES_DA_ORIGEM.microfone), saida: guardadoNaOrigem(CHAVES_DA_ORIGEM.saida) };
  // **A voz da página pode ainda estar nascendo** (o `.wasm` dela carrega com
  // a sessão): espera-se por ela em vez de voltar calado. Voltar calado deixava
  // a sala «SEM ÁUDIO» sem nada ter sido tentado.
  // **Com a voz já de pé, o `ligar` é chamado aqui mesmo, dentro do gesto**: o
  // `AudioContext` e o `play()` do iOS só valem nele. Só a voz que ainda não
  // nasceu é esperada.
  const voz = vozDaPonte.atual;
  const esta = voz ? voz.ligar(pedido) : aVozDaPonte().then((nascida) => nascida.ligar(pedido));
  vozDaSessao.ligando = esta;
  // **A abertura que falha continua guardada, com o erro dentro.** Ela era
  // trocada por `null` e o erro, engolido: se o microfone falhasse antes de o
  // servidor confirmar a entrada (o Chrome do Android sem a permissão do
  // sistema recusa na hora, sem perguntar), quem confirmava a sala achava que
  // nada tinha sido aberto, dizia «SEM ÁUDIO» e deixava a pessoa sem ouvir —
  // com a saída já tocando. Guardada, `conferirAVozDaSessao` lê a etapa do
  // erro e mantém a escuta. Só a própria abertura marca a própria falha.
  esta.catch((falha) => {
    if (vozDaSessao.ligando !== esta) return;
    vozDaSessao.aberturaFalhou = true;
    console.warn(`ponte: o áudio da sala não abriu (etapa: ${falha?.etapaDaVoz ?? "?"}):`, falha);
  });
}

/**
 * **O áudio de quem LIGA, aberto no clique de LIGAR** (pedido do dono: depois
 * do atendimento, quem ligou entra na chamada direto). A entrada na sala vem
 * sem gesto nenhum, quando a outra pessoa atende, e o `AudioContext`, o
 * `play()` do iOS e o pedido do microfone só valem dentro de um. Então quem
 * abre é o clique de LIGAR (`irParaOServidorNativo`, em `camada-servidores.js`),
 * pelo mesmo `ligarOAudioNoGesto` do ENTRAR; o `enter_voice_room` automático
 * reaproveita essa abertura, porque ele não abre outra enquanto ela está de pé.
 *
 * **Nada sai daqui antes da sala**: a captura fica local até o servidor
 * confirmar a entrada e a voz ganhar o transporte (`conferirAVozDaSessao` →
 * `voz.entrar`); sem transporte, o `voz-web.js` descarta o que codifica.
 *
 * **A abertura tem dono** (`dono`): o token do clique que a abriu, o alvo
 * discado e, quando a ligação abre, o `SessaoId` dela
 * (`vincularOAudioDaLigacao`, no `connect` pelo código). E é solta em todo
 * caminho em que esse dono acaba sem a pessoa estar na sala: a ligação que não
 * abre sessão (`soltarOAudioDaLigacao`), a sessão dela que termina, cai ou é
 * largada (`soltarOAudioDaLigacaoDaSessao`, em `sairDaSessaoDaPonte` e no
 * `aoAcabar`), e a entrada sozinha que não deu (a vista pessoal chama o
 * mesmo). Entrar na sala passa a abertura à sala (`enter_voice_room`), e daí
 * em diante quem a solta é a saída da sala, como sempre. **Nunca** a voz de
 * outra sala em uso: com a pessoa dentro de uma sala, nada aqui solta nada.
 * Fora da página (o app, ou um duble de bancada), nada: o áudio nativo não
 * pede gesto.
 */
const audioDaLigacao = { dono: null };

/**
 * **O relógio do dono**, além dos eventos: nenhum caminho que a casca não
 * previu (o aperto parado, uma entrada que lança no meio, um pedido que nunca
 * é gasto, a pergunta do nome sem prazo) deixa o microfone do LIGAR aberto por
 * tempo indefinido. Aberto no clique, o teto é o da tentativa inteira: a
 * preparação da entrada (`PRAZO_DA_PREPARACAO_DA_ENTRADA_MS`, 30 s, em
 * `sessao-web.js`) mais o toque (`PRAZO_DO_TOQUE`, 45 s, em
 * `seele-server/src/campainha.rs`) mais a folga do toque (5 s,
 * `seele-sessao/src/prazos.rs`). Vinculado à sessão da ligação, o prazo é o
 * de entrar na sala depois do atendimento (a entrada sozinha desiste aos 12 s).
 * Vencido, a abertura é solta se ainda é do dono e a pessoa não está numa sala;
 * quem ainda ia entrar cai no painel com o ENTRAR NA SALA, um gesto novo.
 */
const TETO_DO_AUDIO_DO_LIGAR_MS = 30_000 + 45_000 + 5_000;
const PRAZO_DO_AUDIO_DA_LIGACAO_ABERTA_MS = 20_000;

/** (Re)arma o relógio do dono: vencido, solta. */
function armarORelogioDoDono(dono, ms) {
  clearTimeout(dono.relogio);
  dono.relogio = setTimeout(() => {
    if (audioDaLigacao.dono === dono) soltarODonoDaLigacao(dono);
  }, ms);
}

/**
 * Abre o áudio da ligação para `alvo` dentro do clique de LIGAR. Devolve o
 * token desta tentativa (`pedido` é a abertura, quando ela é desta ligação), ou
 * `null` fora da página. Com a voz já numa sala de outra sessão, nada é aberto
 * nem tomado: a entrada nesta reaproveita aquela, como pelo botão.
 */
function abrirOAudioDaLigacaoNoGesto(alvo) {
  if (!PONTE_NO_LUGAR_DO_TAURI) return null;
  const token = { alvo: String(alvo ?? ""), pedido: null };
  if (vozDaSessao.dentro) return token;
  const antes = vozDaSessao.ligando;
  const velho = audioDaLigacao.dono;
  ligarOAudioNoGesto();
  const abertura = vozDaSessao.ligando;
  // Nova, ou a de um LIGAR anterior que ainda não abriu ligação nenhuma: esta
  // tentativa passa a ser a dona, e a anterior não a solta mais.
  const herdada = abertura === antes && velho && velho.sessao === null && velho.abertura === abertura;
  if (abertura && (abertura !== antes || herdada)) {
    if (velho) clearTimeout(velho.relogio);
    const dono = { token, abertura, alvo: token.alvo, sessao: null, relogio: null };
    audioDaLigacao.dono = dono;
    armarORelogioDoDono(dono, TETO_DO_AUDIO_DO_LIGAR_MS);
    token.pedido = abertura;
  }
  return token;
}

/**
 * A ligação para `alvo` abriu a sessão `sessao`: a abertura do clique passa a
 * ser dela, com o prazo curto de entrar na sala. Uma sessão que já acabou (ou
 * nem está no registro) não fica com ela: a abertura é solta.
 */
function vincularOAudioDaLigacao(alvo, sessao) {
  const dono = audioDaLigacao.dono;
  if (!dono || dono.sessao !== null || dono.alvo !== String(alvo ?? "") || typeof sessao !== "number") return;
  const aberta = sessoesDaPonte.get(sessao);
  if (!aberta || aberta.acabou) {
    soltarODonoDaLigacao(dono);
    return;
  }
  dono.sessao = sessao;
  armarORelogioDoDono(dono, PRAZO_DO_AUDIO_DA_LIGACAO_ABERTA_MS);
}

/** Solta a abertura de um dono que acabou, se ela ainda é dele e ninguém está numa sala. */
function soltarODonoDaLigacao(dono) {
  clearTimeout(dono.relogio);
  if (audioDaLigacao.dono === dono) audioDaLigacao.dono = null;
  if (dono.abertura && vozDaSessao.ligando === dono.abertura && !vozDaSessao.dentro) soltarOMicrofoneDaVoz();
}

/**
 * O `conectar` do LIGAR terminou: se a tentativa `token` não abriu ligação
 * (recusada, cancelada, ninguém atendeu, substituída, ou o recuo para a
 * conversa direta, que abre o áudio dela), a abertura dela é solta. A que abriu
 * fica com a sessão.
 */
function soltarOAudioDaLigacao(token) {
  if (!PONTE_NO_LUGAR_DO_TAURI || !token) return;
  const dono = audioDaLigacao.dono;
  if (dono && dono.token === token && dono.sessao === null) soltarODonoDaLigacao(dono);
}

/**
 * A ligação `sessao` acabou, ou a entrada sozinha nela terminou sem a pessoa na
 * sala: a abertura do clique de LIGAR, se é dela, é solta. Um ENTRAR NA SALA
 * depois é um gesto novo, e abre outra.
 */
function soltarOAudioDaLigacaoDaSessao(sessao) {
  if (!PONTE_NO_LUGAR_DO_TAURI) return;
  const dono = audioDaLigacao.dono;
  if (dono && dono.sessao !== null && dono.sessao === sessao) soltarODonoDaLigacao(dono);
}

/**
 * Depois do atendimento: o áudio aberto no clique de LIGAR serve para entrar
 * sozinho na sala? `null` quando serve (e fora da página), ou o porquê quando
 * não: `"microfone"` (o navegador negou, ou não abriu, o microfone) ou `"som"`
 * (o som da página não abriu: o gesto já tinha passado, ou nada foi aberto
 * nele). Espera a abertura terminar: a pergunta do microfone pode estar à vista
 * (quem chama põe o prazo). Quem chama é a vista pessoal
 * (`entrarSozinhoNaSala`), que cai no painel com o ENTRAR NA SALA quando não
 * serve — o toque nele é um gesto novo.
 */
async function conferirOAudioDaLigacao() {
  if (!PONTE_NO_LUGAR_DO_TAURI) return null;
  // A sala de outra sessão já tem o áudio de pé, e entrar nesta o mantém
  // (`focarAVozNaPonte(…, true)`), como pelo botão.
  if (vozDaSessao.dentro) return null;
  const abertura = vozDaSessao.ligando;
  if (!abertura) return "som";
  try {
    await abertura;
  } catch (falha) {
    return falha?.etapaDaVoz === "microfone" ? "microfone" : "som";
  }
  return vozDaSessao.ligando === abertura || vozDaSessao.dentro ? null : "som";
}

/**
 * **A voz segue a sala confirmada**, como a `PortaDaVoz` do desktop: abre
 * quando o servidor já não pode recusar a entrada (o `Pong` do `Ping`
 * marcado), e fecha quando a pessoa sai.
 */
function conferirAVozDaSessao(sessao) {
  const lido = sessao.atender("sala_da_voz", {});
  const sala = lido && !("erro" in lido) ? lido.resposta.sala : null;
  const voz = vozDaPonte.atual;
  if (sala === null) {
    // `Voltou` confirma o transporte, não a reentrada: o assento desejado já
    // existe, mas o confirmado espera o Pong marcado. Preserve a captura até
    // essa decisão; recusa, saída e sala apagada desfazem o desejado no Rust.
    if (lido?.resposta?.desejada != null) return;
    // Quem estava DENTRO e já não está (saiu, foi expulso, a sala acabou):
    // o microfone é solto. Quem ainda não entrou (o `ligar` do gesto espera
    // a confirmação do servidor) mantém a abertura pendente: soltá-la agora
    // derrubaria a entrada que acabou de ser pedida.
    if (vozDaSessao.dentro) {
      sairDaVozDaSessao();
      return;
    }
    // **A entrada que a sala recusou depois** (o `enter_voice_room` já tinha
    // voltado, e a recusa chega por evento: a sala desejada se desfaz no Rust).
    // Sem pedido de sala em voo, sem sala desejada e fora de sala, a abertura
    // não é de ninguém — a não ser a do clique de LIGAR, que tem dono e relógio
    // (`audioDaLigacao`) —, e o microfone não fica aberto fora da sala.
    if (vozDaSessao.ligando && !vozDaSessao.pedindoSala && audioDaLigacao.dono?.abertura !== vozDaSessao.ligando) {
      soltarOMicrofoneDaVoz();
      return;
    }
    mudarAAbertura("fora_de_sala");
    return;
  }
  // A conexão nova da volta tem outro número de voz: a voz sai e entra com ele, e o microfone FICA (outra captura pediria a permissão de novo).
  if (vozDaSessao.dentro && vozDaSessao.numero !== lido.resposta.voz) sairDaVozMantendoOMicrofone();
  if (vozDaSessao.dentro) return;
  if (!vozDaSessao.ligando) {
    mudarAAbertura("sem_aparelho");
    return;
  }
  vozDaSessao.dentro = true;
  mudarAAbertura("abrindo");
  const numero = lido.resposta.voz;
  vozDaSessao.numero = numero;
  const geracao = vozDaSessao.geracao;
  const entrarNaVoz = (comMicrofone) => {
    // A voz de agora, e não a de quando a sala foi conferida: ela pode ter
    // acabado de nascer (ver `ligarOAudioNoGesto`).
    const voz = vozDaPonte.atual;
    if (!voz) {
      vozDaSessao.dentro = false;
      mudarAAbertura("nao_abriu_no_prazo");
      return;
    }
    voz.mudo(comMicrofone ? vozDaSessao.mudo : true);
    voz.isolar(vozDaSessao.isolado);
    voz.modo(BYTE_DO_MODO[modoDeVozGuardado()] ?? 1);
    voz.tecla(vozDaSessao.tecla);
    const sensibilidade = milesimosGuardados(CHAVES_DA_ORIGEM.sensibilidade);
    voz.regua(sensibilidade === null ? 0 : Math.round(sensibilidade * 1000));
    voz.volumeDaTela(vozDaSessao.volumeDaTela);
    voz.calarATela(vozDaSessao.telaCalada);
    // Num servidor cego (ADR 0076), o Opus sai e chega cifrado.
    voz.cego?.(sessao.cego?.ativo() ? vozCegaDaSessao(sessao.cego) : null);
    voz.entrar(sessao.transporteDaVoz, numero);
    // A recepção recomeça as alças: os ganhos se aplicam de novo.
    ganhosAplicados.clear();
    // E a medida recomeça com ela: o jitter da sala de antes não é o desta.
    Object.assign(vozDaSessao.recepcao, { jitterMs: 0, perda: 0 });
    mudarAAbertura(comMicrofone ? "aberto" : "so_ouvindo");
  };
  vozDaSessao.ligando.then(
    () => {
      if (geracao !== vozDaSessao.geracao || !vozDaSessao.dentro || sessao.acabou) return;
      entrarNaVoz(true);
    },
    (falha) => {
      // De outra geração (a abertura velha que termina depois de a nova nascer): nada a escrever.
      if (geracao !== vozDaSessao.geracao) return;
      const doMicrofone = falha?.etapaDaVoz === "microfone";
      // Só a recusa do MICROFONE conta como recusa: o `play()` da saída que o
      // navegador barra também se chama `NotAllowedError`.
      if (doMicrofone && falha.name === "NotAllowedError") recusaDoMicrofone.nestaPagina = true;
      // **O microfone que não abriu não tira a escuta** (0.19): a saída do
      // motor segue de pé, e a pessoa ouve a sala, com a tela dizendo que
      // ninguém a ouve, em vez de ficar sem nada e sem saber por quê.
      if (doMicrofone && vozDaSessao.dentro && !sessao.acabou) {
        entrarNaVoz(false);
        return;
      }
      // **A saída não abriu, e a tela diz** (o `nao_abriu_no_prazo` tem a
      // frase; o `sem_aparelho` não tem nenhuma, e num celular não há console
      // para ler o porquê).
      vozDaSessao.dentro = false;
      mudarAAbertura("nao_abriu_no_prazo");
    },
  );
}

/**
 * **A voz sai da sala E o microfone é solto** (o requisito do dono: o microfone não persiste fora da sala). É a saída REAL: a pessoa saiu, foi
 * expulsa, a sala acabou, ou o foco de voz trocou sem entrar noutra sala. `desligar()` do motor para a faixa (`track.stop()`), o codec e o contexto;
 * a geração sobe, e uma abertura pendente (um `getUserMedia` que ainda não voltou) que resolver depois é DESCARTADA e a faixa que chegou, parada.
 * Entrar de novo (o gesto de ENTRAR NA SALA) abre um `getUserMedia` novo.
 */
function sairDaVozDaSessao() {
  soltarOMicrofoneDaVoz();
}

/**
 * A voz sai da sala, e o microfone FICA: só para a volta da conexão (o número da voz mudou: a voz sai e entra com o novo, na mesma captura) e para
 * a troca de foco que entra noutra sala (o microfone dela foi aberto no gesto). Nunca para uma saída real.
 */
function sairDaVozMantendoOMicrofone() {
  if (vozDaSessao.dentro) {
    vozDaPonte.atual?.sair();
    vozDaSessao.dentro = false;
    vozDaSessao.numero = null;
  }
  mudarAAbertura("fora_de_sala");
}

/** Solta o microfone da página, sem tocar no TESTE do microfone de CONFIGURAÇÕES (outro caminho, com o próprio ciclo): este fica de pé até a pessoa pará-lo. */
function soltarOMicrofoneDaVoz() {
  const voz = vozDaPonte.atual;
  const haCaptura = vozDaSessao.dentro || Boolean(vozDaSessao.ligando);
  Object.assign(vozDaSessao, { dentro: false, numero: null, ligando: null, falando: false });
  vozDaSessao.geracao += 1;
  mudarAAbertura("fora_de_sala");
  if (!haCaptura || !voz) return;
  // Com o teste de CONFIGURAÇÕES aberto, o áudio é dele: só a voz da sala sai, e o `fecharTeste` desliga quando ele acabar.
  if (voz.estadoDoTeste && voz.estadoDoTeste() !== null) {
    voz.sair();
    return;
  }
  voz.desligar().catch(() => {});
}

function mudarAAbertura(abertura) {
  if (vozDaSessao.abertura === abertura) return;
  vozDaSessao.abertura = abertura;
  emitirNaPonte("seele://event", "TelemetryChanged");
}

/** A sessão acabou: a voz da sala fecha, e o microfone é solto. */
function fecharAVozDaSessao() {
  const ligando = vozDaSessao.ligando;
  Object.assign(vozDaSessao, { dentro: false, numero: null, ligando: null, abertura: "fora_de_sala", falando: false });
  vozDaSessao.geracao += 1;
  // **Cancela AGORA**, e não quando a abertura terminar: o `desligar` do motor
  // marca a geração, e uma abertura pendente (o `getUserMedia` que ainda não
  // voltou) para o que receber depois, sem desligar a voz de uma sessão nova.
  if (ligando) vozDaPonte.atual?.desligar().catch(() => {});
}

/** As alças cujo ganho já foi aplicado, e com que ganho. */
const ganhosAplicados = new Map();

/**
 * **Os volumes seguem as pessoas**, como o `seguir_os_volumes` do desktop: a
 * cada volta, o ganho de quem tem volume escolhido, pela alça de agora (quem
 * voltou com outra voz ganha outra alça, e o mesmo ganho).
 */
/** A sessão que tem a voz da página: a do foco (E3), ou a única. */
const aSessaoDaVoz = () => sessoesDaPonte.get(focoDaPonte) ?? sessaoDaPonte.atual;

/**
 * Uma volta da medida da recepção chegou do worklet (`vozDaSessao.recepcao`):
 * o de agora fica para o retrato, e o relato, quando é a vez dele, sai pelo
 * fio da sessão que tem a voz.
 */
function aRecepcaoMediu(medida) {
  const sessao = aSessaoDaVoz();
  if (!sessao || !vozDaSessao.dentro || !medida) return;
  const recepcao = vozDaSessao.recepcao;
  if (Number.isFinite(medida.jitter_ms)) recepcao.jitterMs = medida.jitter_ms;
  recepcao.perda = Number.isFinite(medida.perda) ? medida.perda : 0;
  // Na bateria não há fio: o relato fica para a volta, e o servidor deixa o
  // último envelhecer.
  if (!medida.relato || sessao.acabou || sessao.voltando) return;
  const lido = sessao.atender("relatar_recepcao", medida.relato);
  if (lido?.resposta === true) {
    recepcao.relatos += 1;
    recepcao.ultimoRelato = medida.relato;
  }
}

/** Por quanto tempo o aviso de falha local fica aceso depois do último tropeço: as oito olhadas quietas do `FalhaLocal` do desktop. */
const FALHA_LOCAL_DURA_MS = 4000;

/**
 * **A página que estraga a voz que chegou diz que é ela** (o relato de 13/11/2026: a página deixava metade dos quadros decodificados sem
 * cabeçalho, contava, e o rodapé seguia dizendo que estava tudo bem — a perda medida era zero, porque o datagrama tinha chegado).
 *
 * A voz conta os tropeços da escuta (`tropecosDaEscuta`, na `voz-web.js`): o quadro sem cabeçalho, o decodificador que falhou, a
 * mistura que recusou. Aqui, a cada volta da medida da sessão com a voz, a regra é a do `FalhaLocal` do desktop: falha é o contador
 * **crescer** entre duas olhadas; o aviso acende enquanto acontece e apaga sozinho quando para. Uma abertura nova da voz só põe a régua
 * (o que a anterior contou não é falha desta), e um total menor que o visto também.
 *
 * Quando acende, o que cresceu vai ao console, que é onde o registro da página mora (`registrar_da_janela`).
 */
function olharOsTropecosDaVoz(agora = performance.now()) {
  const voz = vozDaPonte.atual;
  const regua = vozDaSessao.tropecos;
  const total = voz?.tropecosDaEscuta?.() ?? 0;
  if (regua.geracao !== vozDaSessao.geracao) {
    Object.assign(regua, { visto: total, ate: 0, geracao: vozDaSessao.geracao });
  } else if (total > regua.visto) {
    if (!vozDaSessao.falhaLocal) {
      console.warn(`ponte: a voz que chegou não está tocando inteira nesta página (a máquina, e não a rede): ${total - regua.visto} tropeços da escuta desde a última olhada, ${total} ao todo`);
    }
    regua.ate = agora + FALHA_LOCAL_DURA_MS;
  }
  regua.visto = total;
  const acesa = agora < regua.ate;
  if (acesa === vozDaSessao.falhaLocal) return;
  vozDaSessao.falhaLocal = acesa;
  emitirNaPonte("seele://event", "TelemetryChanged");
}

async function seguirOsVolumes() {
  // Os ganhos são da mistura, que toca só a sessão com o foco (E3).
  const sessao = aSessaoDaVoz();
  const voz = vozDaPonte.atual;
  if (!sessao || !voz || !vozDaSessao.dentro) return;
  // **Os volumes estão na instância da SESSÃO, e as alças da mistura na da
  // PÁGINA** (medido pelo browser-signaling no servidor real: `ganhosDaVoz()`
  // devolvia `{}`). O `ganhosNaMistura` leva um ao outro num bloco opaco.
  const daPagina = (await carregarOWasmDaPagina()).instancia.exports;
  if (vozDaPonte.atual !== voz) return;
  for (const [alca, ganho] of sessao.ganhosNaMistura(daPagina)) {
    if (ganhosAplicados.get(alca) === ganho) continue;
    voz.ganho(alca, ganho);
    ganhosAplicados.set(alca, ganho);
  }
}

/** Se esta página pode ter áudio: o `quer_audio` do desktop. */
const audioDisponivel = () => Boolean(navigator.mediaDevices?.getUserMedia) && typeof AudioContext === "function";

/** O modo de voz guardado nesta origem (o `modo_de_voz_escolhido`). */
function modoDeVozGuardado() {
  const guardado = guardadoNaOrigem(CHAVES_DA_ORIGEM.modo);
  return MODOS_DE_VOZ.includes(guardado) ? guardado : "VoiceActivated";
}

// ------------------------------------------------------------ o arquivo por alça

/**
 * As regras do desktop para um arquivo, **JSON estrito**: `tests/web.rs` as
 * confere contra o `main.rs`. O tipo de um arquivo sai da extensão, pela
 * tabela do `tipo_alegado`, e não do `File.type`; uma imagem colada ganha a
 * extensão e o teto do `guardar_colado`.
 */
const REGRAS_DO_ARQUIVO = Object.freeze({
  "tipos_por_extensao": {
    "png": "image/png",
    "jpg": "image/jpeg",
    "jpeg": "image/jpeg",
    "gif": "image/gif",
    "webp": "image/webp",
    "pdf": "application/pdf",
    "txt": "text/plain",
    "md": "text/plain",
    "opus": "audio/opus",
    "mp3": "audio/mpeg",
    "wav": "audio/wav",
    "mp4": "video/mp4"
  },
  "tipo_desconhecido": "application/octet-stream",
  "extensao_da_colagem": {
    "image/png": "png",
    "image/jpeg": "jpg",
    "image/gif": "gif",
    "image/webp": "webp"
  },
  "maior_colagem_bytes": 26214400
});

/**
 * **No navegador não há caminho de disco** (`F4/ponte-no-pc.md`, «O arquivo
 * sem caminho»). A forma das chamadas não muda: o «caminho» é uma alça opaca
 * (`web-arquivo:N`), e o `File` ou o `Blob` mora aqui, sob ela. Uma alça que
 * não está aqui (desconhecida, ou já solta) é recusada como o desktop recusa
 * um caminho que não existe.
 */
const ALCAS_DA_PONTE = new Map();

/**
 * O teto do mapa. A casca guarda um anexo pendente por vez; o resto é o que
 * ela trocou ou desistiu de mandar, e ela não avisa quando desiste
 * (`tirarAnexo` não chama a ponte). As mais velhas saem primeiro.
 */
const TETO_DE_ALCAS = 16;

/**
 * Um `Blob` colado está **todo na memória**, e um `File` escolhido não. Das
 * coladas, ficam só as mais novas.
 */
const TETO_DE_COLADOS = 2;

let ultimaAlcaDaPonte = 0;

/** Guarda um arquivo sob uma alça nova, e solta o que passou do teto. */
function guardarSobAlca(arquivo, nome, colado = false) {
  ultimaAlcaDaPonte += 1;
  const alca = `web-arquivo:${ultimaAlcaDaPonte}`;
  ALCAS_DA_PONTE.set(alca, { arquivo, nome, colado });
  const colados = [...ALCAS_DA_PONTE].filter(([, guardado]) => guardado.colado);
  for (const [velha] of colados.slice(0, -TETO_DE_COLADOS)) ALCAS_DA_PONTE.delete(velha);
  for (const velha of [...ALCAS_DA_PONTE.keys()].slice(0, -TETO_DE_ALCAS)) ALCAS_DA_PONTE.delete(velha);
  return alca;
}

/** O tipo que o nome alega, pela extensão: o `tipo_alegado` do desktop. */
function tipoAlegado(nome) {
  const ponto = nome.lastIndexOf(".");
  const extensao = ponto === -1 ? null : minusculasAscii(nome.slice(ponto + 1));
  return extensao !== null && Object.hasOwn(REGRAS_DO_ARQUIVO.tipos_por_extensao, extensao)
    ? REGRAS_DO_ARQUIVO.tipos_por_extensao[extensao]
    : REGRAS_DO_ARQUIVO.tipo_desconhecido;
}

/** O `ArquivoEscolhido` do desktop, com a alça no lugar do caminho. */
function descreverAlca(alca) {
  const guardado = ALCAS_DA_PONTE.get(alca);
  if (!guardado) return null;
  return { caminho: alca, nome: guardado.nome, tamanho: guardado.arquivo.size, tipo: tipoAlegado(guardado.nome) };
}

/**
 * **O arraste, só no PC.** A ponte ouve o `drop` do documento, guarda cada
 * arquivo sob uma alça e emite o mesmo `tauri://drag-drop` que a casca já ouve
 * (`tela-sessao.js`). Só quando o que se arrasta são arquivos: arrastar texto
 * para um campo continua sendo do navegador. E não mais que o teto, para a
 * alça do primeiro, que é a que a casca usa, não sair no meio.
 */
function ouvirOArraste() {
  const temArquivos = (evento) => Array.from(evento.dataTransfer?.types ?? []).includes("Files");
  document.addEventListener("dragover", (evento) => {
    if (temArquivos(evento)) evento.preventDefault();
  });
  document.addEventListener("drop", (evento) => {
    if (!temArquivos(evento)) return;
    evento.preventDefault();
    const arquivos = Array.from(evento.dataTransfer.files ?? []).slice(0, TETO_DE_ALCAS);
    if (arquivos.length === 0) return;
    emitirNaPonte("tauri://drag-drop", {
      paths: arquivos.map((arquivo) => guardarSobAlca(arquivo, arquivo.name)),
      position: { x: evento.clientX ?? 0, y: evento.clientY ?? 0 },
    });
  });
}

// ------------------------------------------------------------- os anexos

/** Onde o navegador grava um anexo salvo, para a frase do SALVAR: a página não vê a pasta. */
const PASTA_DO_NAVEGADOR = "a pasta de downloads do navegador";

/** O passo do andamento de um anexo: o bloco do `seele_proto::attachment`. */
const BLOCO_DO_ANEXO = 64 * 1024;

/** Um `TransferChanged` para a casca, como o do desktop. */
const transferencia = (transfer) => emitirNaPonte("seele://event", { TransferChanged: { transfer } });

/**
 * **Um anexo pedido ao servidor**, inteiro na memória, ou o porquê de não.
 * `teto` desiste ao saber o tamanho (a prévia não lê mais que o dela), e
 * `aoAndar(feito, total)` diz o andamento. Resolve `{ bytes }`, `{ grande }`
 * ou `{ naoVeio }`, sempre com a `descricao` que o histórico tem dele (o nome,
 * o tipo alegado, o tamanho); rejeita `"NotConnected"` se a sessão acaba antes.
 */
function receberUmAnexo(sessao, anexo, opcoes = {}) {
  const teto = opcoes.teto ?? Infinity;
  return new Promise((responder, rejeitar) => {
    let descricao = null;
    const resolver = (lido) => responder({ ...lido, descricao });
    const pedacos = [];
    let total = 0;
    let feito = 0;
    sessao.receberOAnexo(anexo, {
      abriu(tamanho, cancelar) {
        total = tamanho;
        if (tamanho > teto) {
          cancelar();
          resolver({ grande: true });
        }
      },
      pedaco(bytes) {
        pedacos.push(bytes);
        feito += bytes.length;
        opcoes.aoAndar?.(feito, total);
      },
      chegou(inteiro) {
        if (!inteiro) return resolver({ naoVeio: true });
        const bytes = new Uint8Array(feito);
        let onde = 0;
        for (const pedaco of pedacos) {
          bytes.set(pedaco, onde);
          onde += pedaco.length;
        }
        // Num servidor cego o que desce é o cifrado (ADR 0076): o que não abre
        // é dito como o que não veio.
        if (sessao.cego?.ativo()) {
          try {
            return resolver({ bytes: sessao.cego.anexoDecifrado(bytes) });
          } catch (falha) {
            console.warn("ponte: um anexo cego não abriu:", falha);
            return resolver({ naoVeio: true });
          }
        }
        resolver({ bytes });
      },
      acabou: () => rejeitar("NotConnected"),
    });
    const pedido = sessao.atender("pedir_anexo", { anexo });
    if (!pedido || "erro" in pedido) rejeitar(pedido?.erro ?? "NotConnected");
    else descricao = pedido.resposta;
  });
}

/** Entrega bytes ao download do navegador, com o nome conferido. */
function baixar(bytes, nome) {
  const endereco = URL.createObjectURL(new Blob([bytes]));
  const ancora = document.createElement("a");
  ancora.href = endereco;
  ancora.download = nome;
  ancora.hidden = true;
  document.body.append(ancora);
  ancora.click();
  ancora.remove();
  setTimeout(() => URL.revokeObjectURL(endereco), 60_000);
}

/** O SHA-256 dos bytes, em hex: o `content_hash` do cabeçalho do envio. */
async function hashDoArquivo(bytes) {
  return hexDe(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)));
}

/**
 * **O envio de um anexo**, depois de a casca ter o número: o fluxo próprio, o
 * cabeçalho que o `.wasm` montou e os bytes em blocos, com o andamento. O fim é
 * o do desktop: `Sent`, `Refused` quando o servidor para o fluxo, `Fell` quando
 * ele cai.
 */
async function subirOAnexo(sessao, id, cabecalho, bytes) {
  let escritor;
  try {
    escritor = (await sessao.abrirUmFluxo()).getWriter();
    await escritor.write(new Uint8Array(cabecalho));
    for (let feito = 0; feito < bytes.length; ) {
      const bloco = bytes.subarray(feito, feito + BLOCO_DO_ANEXO);
      await escritor.write(bloco);
      feito += bloco.length;
      transferencia({ kind: "Sending", client_message_id: id, done: feito, total: bytes.length });
    }
    await escritor.close();
    transferencia({ kind: "Sent", client_message_id: id });
  } catch (falha) {
    const parado = falha && falha.source === "stream";
    transferencia({ kind: parado ? "Refused" : "Fell", client_message_id: id });
  }
}

// ----------------------------------------------------- a prévia de um link

/** O prazo de uma busca de prévia: o do `buscar_com_teto` do desktop. */
const PRAZO_DA_PREVIA_MS = 15_000;

/**
 * **Os bytes de um endereço, até o teto da prévia**: o `buscar_com_teto` do
 * desktop, pelo `fetch` do navegador — sem cookie, sem referência, e com o
 * corpo cortado ao passar do teto. O navegador segue os redirecionamentos e
 * resolve os nomes por conta própria (o desktop confere cada um; aqui o que
 * protege é a regra de rede privada do navegador), e só lê o que o site libera
 * a uma página de fora (CORS): o que ele não libera volta como `NaoRespondeu`.
 */
async function buscarComTeto(endereco) {
  const teto = CONSTANTES_DO_DESKTOP.regras_de_previa.limit;
  let resposta;
  try {
    resposta = await fetch(endereco, {
      credentials: "omit",
      referrerPolicy: "no-referrer",
      cache: "no-store",
      signal: AbortSignal.timeout(PRAZO_DA_PREVIA_MS),
    });
  } catch (falha) {
    return Promise.reject({
      NaoRespondeu: `O site não respondeu ou não deixa mostrar a imagem aqui. (Detalhe: ${falha && falha.name ? falha.name : falha}.)`,
    });
  }
  if (!resposta.ok) return Promise.reject({ NaoRespondeu: `o site respondeu ${resposta.status}` });
  const alegado = minusculasAscii((resposta.headers.get("content-type") ?? "").split(";")[0].trim());
  const pedacos = [];
  let lidos = 0;
  const leitor = resposta.body.getReader();
  for (;;) {
    const { value, done } = await leitor.read();
    if (done) break;
    lidos += value.length;
    if (lidos > teto) {
      leitor.cancel().catch(() => {});
      return Promise.reject("GrandeDemais");
    }
    pedacos.push(value);
  }
  const bytes = new Uint8Array(lidos);
  let onde = 0;
  for (const pedaco of pedacos) {
    bytes.set(pedaco, onde);
    onde += pedaco.length;
  }
  return { alegado, bytes };
}

/**
 * O `data:` de uns bytes que o juiz do desktop desenha, ou `null`.
 *
 * **Reduzido ao lugar em que aparece**, pelo mesmo caminho da prévia de um
 * anexo. A imagem que declara pixels demais rejeita com as medidas e o teto,
 * no formato do desktop (`FalhaNaPrevia::PixelsDemais`): a conversa a diz no
 * lugar da imagem, em vez de mostrar só o link.
 */
async function desenhavel({ alegado, bytes }) {
  const { instancia } = await carregarOWasmDaPagina();
  const previa = fronteiraDaLigacao(instancia.exports).previa({ attachment: 0, claimed: alegado, chegada: "bytes" }, bytes);
  const recusa = previa.refusal;
  if (recusa?.kind === "TooManyPixels") {
    return Promise.reject({ PixelsDemais: { largura: recusa.width, altura: recusa.height, teto: recusa.limit } });
  }
  return previa.image;
}

/** Se o endereço é de um domínio de GIF desta máquina, ou de um subdomínio dele. */
function eDeUmDominioDeGif(endereco) {
  let host;
  try {
    host = minusculasAscii(new URL(endereco).hostname);
  } catch {
    return false;
  }
  return CONSTANTES_DO_DESKTOP.dominios_de_gif.some((dominio) => host === dominio || host.endsWith(`.${dominio}`));
}

// ------------------------------------------------------------- as imagens

/**
 * **A escada do ícone do desktop** (`apps/seele-app/src/icone.rs`), JSON
 * estrito: `tests/web.rs` a confere contra o `DEGRAUS` de lá. Cada degrau é o
 * maior lado e os bits por canal de cor; a primeira imagem que cabe no teto do
 * fio (`regras_do_icone_do_server`) vale. E o teto do arquivo de origem, acima
 * do qual não se lê.
 */
const REGRAS_DO_ICONE = Object.freeze({
  "degraus": [[256, 8], [256, 5], [256, 4], [192, 4], [160, 4], [128, 3], [96, 3], [64, 2]],
  "teto_da_origem": 12582912
});

/**
 * **O seletor de imagem, dentro do gesto**: nenhum `await` antes do
 * `click()`, como o `escolher_arquivo`. Desistir resolve `null`.
 */
function escolherUmaImagem() {
  // Os formatos que o `image` do desktop lê (PNG, JPEG, WebP e GIF): o iOS
  // converte a foto HEIC para um deles ao entregar.
  return abrirOSeletor("image/png,image/jpeg,image/webp,image/gif");
}

/**
 * **A imagem escolhida, virada num ícone que cabe**: o `icone::encolher` do
 * desktop, pela escada dele, com o canvas no lugar do `image`. Os bytes não são
 * os do desktop (o PNG do navegador é outro codificador), e a regra é a mesma:
 * menos cores antes de menos pixels, a proporção mantida, nunca ampliar, e o
 * alfa intacto. `null` quando não é imagem, ou quando nem o último degrau cabe.
 */
async function encolherAImagem(arquivo) {
  const { limite_bytes: teto } = CONSTANTES_DO_DESKTOP.regras_do_icone_do_server;
  if (arquivo.size > REGRAS_DO_ICONE.teto_da_origem) return null;
  let imagem;
  try {
    imagem = await createImageBitmap(arquivo);
  } catch {
    return null;
  }
  try {
    for (const [ladoMaximo, bits] of REGRAS_DO_ICONE.degraus) {
      const escala = Math.min(1, ladoMaximo / Math.max(imagem.width, imagem.height));
      const largura = Math.max(1, Math.round(imagem.width * escala));
      const altura = Math.max(1, Math.round(imagem.height * escala));
      const tela = document.createElement("canvas");
      tela.width = largura;
      tela.height = altura;
      const contexto = tela.getContext("2d");
      contexto.imageSmoothingQuality = "high";
      contexto.drawImage(imagem, 0, 0, largura, altura);
      if (bits < 8) achatarAsCores(contexto, largura, altura, bits);
      const png = await new Promise((resolver) => tela.toBlob(resolver, "image/png"));
      if (png && png.size <= teto) return new Uint8Array(await png.arrayBuffer());
    }
    return null;
  } finally {
    imagem.close();
  }
}

/** Cada canal de cor em `bits` níveis, o preto preto e o branco branco: o `achatar_cores` do desktop. */
function achatarAsCores(contexto, largura, altura, bits) {
  const quadro = contexto.getImageData(0, 0, largura, altura);
  const passo = 255 / Math.max(1, 2 ** bits - 1);
  for (let i = 0; i < quadro.data.length; i += 4) {
    for (let canal = 0; canal < 3; canal += 1) {
      quadro.data[i + canal] = Math.min(255, Math.max(0, Math.round(Math.round(quadro.data[i + canal] / passo) * passo)));
    }
  }
  contexto.putImageData(quadro, 0, 0);
}

/** Um `data:` de PNG, como o `meu_retrato` do desktop o devolve. */
function dataUriDoPng(bytes) {
  let binario = "";
  for (const byte of bytes) binario += String.fromCharCode(byte);
  return `data:image/png;base64,${btoa(binario)}`;
}

/** Os bytes de um `data:` em base64, ou `null`. */
function bytesDoDataUri(uri) {
  const virgula = typeof uri === "string" ? uri.indexOf(",") : -1;
  if (virgula < 0) return null;
  try {
    return Uint8Array.from(atob(uri.slice(virgula + 1)), (letra) => letra.charCodeAt(0));
  } catch {
    return null;
  }
}

/** O que a origem guarda, ou `null` quando ela não guarda ou não deixa ler. */
function guardadoNaOrigem(chave) {
  try {
    return localStorage.getItem(chave);
  } catch {
    return null;
  }
}

/**
 * Grava na origem (`null` apaga), e diz se conseguiu. Sem armazenamento
 * (navegação privada, cota), a escolha não fica: quem chama diz isso.
 */
function gravarNaOrigem(chave, valor) {
  try {
    if (valor === null) localStorage.removeItem(chave);
    else localStorage.setItem(chave, valor);
    return true;
  } catch {
    return false;
  }
}

/** As chaves da origem: as preferências deste aparelho. */
const CHAVES_DA_ORIGEM = Object.freeze({
  apelido: "seele.apelido",
  retrato: "seele.retrato",
  previas: "seele.previas",
  saida: "seele.saida",
  modo: "seele.modo-de-voz",
  microfone: "seele.microfone",
  sensibilidade: "seele.sensibilidade-da-voz",
  reducao: "seele.reducao-de-ruido",
  tecla: "seele.tecla-de-falar",
  // As notificações do navegador (`sim` ou `nao`); sem valor, desligadas.
  notificacoes: "seele.notificacoes",
  // Os efeitos dos outros (2.0.6), em JSON; sem valor, tudo automático.
  efeitos: "seele.efeitos-dos-outros",
  // O tema da moldura (2.0.7): `claro`, `escuro` ou `sistema`; sem valor, escuro.
  tema: "seele.tema-da-janela",
});

/** Os temas que a moldura escolhe, os mesmos do `TemaDaJanela` do app. */
const TEMAS_DA_JANELA = Object.freeze(["claro", "escuro", "sistema"]);

/** Um valor de efeito: `true`, `false` ou `null` (automático). */
function valorDeEfeito(valor) {
  return valor === true || valor === false ? valor : null;
}

/** Os efeitos dos outros guardados nesta origem, cada um tri-estado. */
function efeitosDosOutrosNaOrigem() {
  let lido = null;
  try {
    lido = JSON.parse(guardadoNaOrigem(CHAVES_DA_ORIGEM.efeitos) ?? "null");
  } catch {
    lido = null;
  }
  const de = (nome) => valorDeEfeito(lido?.[nome]);
  return { brilho: de("brilho"), carimbo: de("carimbo"), moldura: de("moldura"), selo: de("selo"), banner: de("banner") };
}

/**
 * A regra da voz que o desktop aplica sem sessão, **JSON estrito**:
 * `tests/web.rs` a confere contra o `seele_ffi`. Sem redução de ruído, a
 * abertura padrão do portão é esta, e não a de com supressão.
 */
const REGRAS_DA_VOZ = Object.freeze({
  "abertura_sem_supressao_dbfs": -42
});

/** Os modos de voz do desktop (`VoiceMode`). */
const MODOS_DE_VOZ = Object.freeze(["PushToTalk", "VoiceActivated", "Open"]);

/**
 * A voz da página (`voz-web.js`), nascida no primeiro uso: por ora, o teste do
 * microfone. Uma carga que falhou não fica guardada.
 */
const vozDaPonte = { atual: null, nascendo: null };

/**
 * O que o motor da voz conta à ponte. Só o fim da página importa aqui: o áudio
 * fechou (`pagehide`, `freeze`), e o estado da ponte diz que a voz não está
 * ligada, em vez de «aberta». Nada reabre o microfone sozinho: quem volta entra
 * na sala de novo, com um gesto (`ligarOAudioNoGesto`).
 */
function aoEventoDaVoz(evento) {
  if (evento && evento.tipo === "recepcao") {
    aRecepcaoMediu(evento.medida);
    return;
  }
  // Alguém começou ou parou de falar, eu ou quem se ouve: a tela redesenha agora.
  if (evento && evento.tipo === "falando") {
    vozDaSessao.falando = evento.falando;
    emitirNaPonte("seele://event", "TelemetryChanged");
    return;
  }
  // O microfone que só abriu sem o cancelamento de eco (o motor tentou com ele,
  // e a faixa chegou encerrada): a sala diz isso a quem fala, em uma frase.
  if (evento && evento.tipo === "audio-ligado") {
    vozDaSessao.semEco = Boolean(evento.semEcoPorque);
    return;
  }
  // **O sistema pausou o som da sala** (no celular, outro aplicativo que toca
  // som toma o áudio): a tela diz, em vez de a pessoa voltar e achar que a sala
  // está em silêncio. Quando a saída volta a tocar, a tela volta ao que era.
  if (evento && evento.tipo === "saida") {
    const tocando = evento.estado === "tocando";
    if (!tocando && (vozDaSessao.abertura === "aberto" || vozDaSessao.abertura === "so_ouvindo")) {
      vozDaSessao.aberturaAntesDaPausa = vozDaSessao.abertura;
      mudarAAbertura("som_pausado");
    } else if (tocando && vozDaSessao.abertura === "som_pausado") {
      mudarAAbertura(vozDaSessao.aberturaAntesDaPausa ?? "aberto");
    }
    return;
  }
  if (!evento || evento.tipo !== "audio-fechado") return;
  vozDaSessao.semEco = false;
  // **O microfone que parou em uso** (o navegador ou o sistema encerrou a
  // faixa): dentro da sala, a tela diz SEM ÁUDIO, e não «fora de sala», que não
  // acusa falta de nada. Um gesto (sair e entrar) abre de novo.
  const perdeuNaSala = evento.motivo === "captura-perdida" && vozDaSessao.dentro;
  if (perdeuNaSala) console.warn("ponte: o microfone parou durante a sala (a faixa foi encerrada pelo navegador ou pelo sistema)");
  Object.assign(vozDaSessao, { dentro: false, numero: null, ligando: null, abertura: perdeuNaSala ? "sem_aparelho" : "fora_de_sala", falando: false });
  vozDaSessao.geracao += 1;
  emitirNaPonte("seele://event", "TelemetryChanged");
}

function aVozDaPonte() {
  if (!vozDaPonte.nascendo) {
    vozDaPonte.nascendo = carregarOWasmDaPagina().then(({ bytes, instancia }) => {
      vozDaPonte.atual = criarVozDoNavegador({ wasm: instancia.exports, bytesDoWasm: bytes, aoAcontecer: aoEventoDaVoz });
      return vozDaPonte.atual;
    });
    vozDaPonte.nascendo.catch(() => {
      vozDaPonte.nascendo = null;
    });
  }
  return vozDaPonte.nascendo;
}

/**
 * Por que o microfone não abriu, numa frase. O desktop devolve a do aparelho;
 * aqui quem recusa é o navegador, e cada recusa dele tem um conserto
 * diferente.
 */
function fraseDoMicrofoneQueNaoAbriu(erro) {
  const nome = erro && erro.name;
  if (nome === "NotAllowedError") {
    return "O navegador não deu o microfone a esta página. Permita o microfone nos ajustes do site e tente de novo.";
  }
  if (nome === "NotFoundError") return "Este aparelho não mostrou nenhum microfone ao navegador.";
  if (nome === "SeeleCapturaEncerrada") {
    return "O microfone abriu e parou na mesma hora: o sistema não entregou o som ao navegador. Tente de novo; se repetir, reinicie o navegador.";
  }
  if (nome === "NotReadableError") {
    return "O microfone não abriu: outro programa pode estar com ele, ou o sistema não o entregou ao navegador.";
  }
  return `O microfone não abriu, e o navegador não disse por quê. Feche outros programas que usam o microfone, recarregue a página e tente de novo (${nome ?? "erro"}).`;
}

/**
 * A recusa do microfone que o `getUserMedia` deu nesta página
 * (`NotAllowedError`). Só na memória: ela vale enquanto a página vive, que é o
 * tempo em que o navegador a mantém sem perguntar de novo.
 */
const recusaDoMicrofone = { nestaPagina: false };

/** O teste do microfone com o que está guardado nesta origem. */
async function abrirOTesteNaPonte() {
  let voz;
  try {
    voz = await aVozDaPonte();
  } catch (erro) {
    return Promise.reject(`A voz não carregou nesta página. Recarregue a página e tente de novo (${erro && erro.name ? erro.name : "erro"}).`);
  }
  const supressao = milesimosGuardados(CHAVES_DA_ORIGEM.reducao) ?? CONSTANTES_DO_DESKTOP.controles_da_voz.supressao;
  const escolhida = milesimosGuardados(CHAVES_DA_ORIGEM.sensibilidade);
  try {
    await voz.abrirTeste({
      microfone: guardadoNaOrigem(CHAVES_DA_ORIGEM.microfone),
      saida: guardadoNaOrigem(CHAVES_DA_ORIGEM.saida),
      supressao: supressao > 0,
      abertura: escolhida === null ? 0 : Math.round(escolhida * 1000),
    });
  } catch (erro) {
    if (erro && erro.name === "NotAllowedError") recusaDoMicrofone.nestaPagina = true;
    return Promise.reject(fraseDoMicrofoneQueNaoAbriu(erro));
  }
  recusaDoMicrofone.nestaPagina = false;
  return null;
}

/** Um número guardado em milésimos, como as preferências do desktop o guardam. */
function milesimosGuardados(chave) {
  const texto = guardadoNaOrigem(chave);
  const milesimos = texto === null ? NaN : Number(texto);
  return Number.isInteger(milesimos) ? milesimos / 1000 : null;
}

/**
 * Os controles da voz sem sessão, pela regra do `controles_da_voz` do desktop:
 * a força guardada (ou a padrão), a abertura escolhida (ou a padrão daquela
 * força) e os extremos do portão.
 */
function controlesDaVozGuardados() {
  const padrao = CONSTANTES_DO_DESKTOP.controles_da_voz;
  const supressao = milesimosGuardados(CHAVES_DA_ORIGEM.reducao) ?? padrao.supressao;
  const escolhida = milesimosGuardados(CHAVES_DA_ORIGEM.sensibilidade);
  return {
    supressao,
    abertura_dbfs:
      escolhida ?? (supressao > 0 ? padrao.abertura_dbfs : REGRAS_DA_VOZ.abertura_sem_supressao_dbfs),
    abertura_escolhida: escolhida !== null,
    abertura_minima_dbfs: padrao.abertura_minima_dbfs,
    abertura_maxima_dbfs: padrao.abertura_maxima_dbfs,
  };
}

/**
 * As saídas de som do PC, na forma do `PlaybackDevice` do desktop. Sem os
 * pseudo-aparelhos do navegador (`default` e `communications` repetem um
 * aparelho de verdade; o padrão é o do mesmo grupo do `default`) e sem os ids
 * vazios que ele dá antes de o microfone ser permitido. **Onde não há
 * `setSinkId`** não há como tocar noutra saída, e a lista é vazia: a casca diz
 * que esta máquina não listou nada, e o som sai pela do sistema.
 */
async function saidasDeSom() {
  if (!("setSinkId" in window.HTMLMediaElement.prototype)) return [];
  return aparelhosDoTipo("audiooutput", "Saída de som");
}

/**
 * Os aparelhos de um tipo, como o desktop os lista (`CaptureDevice`,
 * `PlaybackDevice`): sem os pseudo-aparelhos, sem os ids vazios, e com o
 * padrão pelo grupo do `default`. Um aparelho sem nome (o navegador só os
 * nomeia depois da permissão) leva o número dele.
 */
async function aparelhosDoTipo(tipo, semNome) {
  const aparelhos = (await navigator.mediaDevices.enumerateDevices()).filter((aparelho) => aparelho.kind === tipo);
  const grupoDoPadrao = aparelhos.find((aparelho) => aparelho.deviceId === "default")?.groupId;
  return aparelhos
    .filter((aparelho) => aparelho.deviceId !== "" && !["default", "communications"].includes(aparelho.deviceId))
    .map((aparelho, ordem) => ({
      id: aparelho.deviceId,
      name: aparelho.label || `${semNome} ${ordem + 1}`,
      default: grupoDoPadrao !== undefined && aparelho.groupId === grupoDoPadrao,
    }));
}

/**
 * Sem tab nem quebra de linha: o `sanitise` das preferências do desktop
 * (`seele-core/src/preferences.rs`). Lá é o formato do arquivo; aqui, que um
 * apelido ou um domínio guardado não ganhe uma quebra que o de lá não teria.
 */
const semQuebras = (texto) => texto.replace(/[\t\n\r]/g, "");

/** Minúsculas só no ASCII, como o `to_ascii_lowercase` do Rust. */
const minusculasAscii = (texto) => texto.replace(/[A-Z]/g, (letra) => letra.toLowerCase());

/** Os domínios com a prévia liberada neste aparelho (ADR 0053). */
function previasConsentidas() {
  try {
    const lista = JSON.parse(guardadoNaOrigem(CHAVES_DA_ORIGEM.previas) ?? "[]");
    return Array.isArray(lista) ? lista.filter((dominio) => typeof dominio === "string") : [];
  } catch {
    return [];
  }
}

/** O `previa_consentida` do desktop: o domínio, ou um subdomínio dele. */
const previaConsentida = (lista, alvo) =>
  lista.some((liberado) => alvo === liberado || alvo.endsWith(`.${liberado}`));

/**
 * O endereço que pode sair para uma aba nova, ou a recusa: o
 * `endereco_que_pode_sair` do desktop (`main.rs`). Só `http` e `https`: o resto
 * (`javascript:`, `data:`, `file:` e os esquemas que abrem programas) é alguém
 * de fora escolhendo o que roda aqui.
 */
function enderecoQuePodeSair(bruto) {
  const url = bruto.trim();
  if (new TextEncoder().encode(url).length > 2048) return { recusa: "Endereço longo demais." };
  const minusculo = minusculasAscii(url);
  if (!minusculo.startsWith("http://") && !minusculo.startsWith("https://")) {
    return {
      recusa:
        "Por segurança, só abrimos links de sites (http ou https): outro tipo de link poderia abrir um programa neste aparelho.",
    };
  }
  if (/[\s\p{Cc}]/u.test(url)) return { recusa: "Endereço inválido: tem espaço ou caractere estranho." };
  if (url.length <= "https://".length) return { recusa: "Endereço vazio." };
  return { alvo: url };
}

/** O arquivo do teste de conexão, ao lado desta página, na mesma origem. */
const PAGINA_DO_TESTE_DE_REDE = "diagnostico-rede.html";

/**
 * **O endereço do teste de conexão desta origem**, com o nome da falha que a
 * tela mostrou, quando ele é um nome: o `endereco_do_teste_de_rede` do desktop.
 *
 * Relativo à página, e sem escrever origem nenhuma: a página fala com a origem
 * dela pelo caminho. Só letras e números entram na consulta, que chega ao
 * registro de acesso de quem serve a página: um identificador de falha cabe
 * ali, e um endereço, um apelido ou um link, não.
 */
function enderecoDoTesteDeRede(falha) {
  const endereco = new URL(PAGINA_DO_TESTE_DE_REDE, location.href);
  const nome = typeof falha === "string" ? falha.trim() : "";
  if (/^[A-Za-z0-9]{1,40}$/.test(nome)) endereco.searchParams.set("erro", nome);
  return endereco.href;
}

// ------------------------------------------------------------ os MODs da sessão

/**
 * **O armazém dos pacotes desta origem**: o `mod-packages` do desktop, num
 * IndexedDB à parte da identidade, endereçado pelo conteúdo. Cada pacote é
 * `{ hash, id, versao, arquivos: [[caminho, bytes], …] }`, guardado sob o hash
 * que a conferência deu, e lido de novo pelas regras do desktop (o `.wasm`
 * confere o conteúdo contra o hash a cada leitura, como o `ler_por_hash`).
 */
const ARMAZEM_DOS_MODS = Object.freeze({ banco: "seele-mods", versao: 1, pacotes: "pacotes" });

/** O prazo de cada busca ao catálogo: o do `cliente()` do desktop. */
const PRAZO_DO_CATALOGO_MS = 20000;

function abrirOArmazemDosMods() {
  return new Promise((resolver, rejeitar) => {
    const pedido = indexedDB.open(ARMAZEM_DOS_MODS.banco, ARMAZEM_DOS_MODS.versao);
    pedido.onupgradeneeded = () => pedido.result.createObjectStore(ARMAZEM_DOS_MODS.pacotes, { keyPath: "hash" });
    pedido.onsuccess = () => resolver(pedido.result);
    pedido.onerror = () => rejeitar(pedido.error);
  });
}

/** Uma transação no armazém; resolve com o resultado do pedido que `fazer` devolve. */
async function noArmazemDosMods(modo, fazer) {
  const banco = await abrirOArmazemDosMods();
  try {
    return await new Promise((resolver, rejeitar) => {
      const transacao = banco.transaction(ARMAZEM_DOS_MODS.pacotes, modo);
      const pedido = fazer(transacao.objectStore(ARMAZEM_DOS_MODS.pacotes));
      transacao.oncomplete = () => resolver(pedido?.result);
      transacao.onerror = () => rejeitar(transacao.error);
      transacao.onabort = () => rejeitar(transacao.error);
    });
  } finally {
    banco.close();
  }
}

const pacotesGuardados = () => noArmazemDosMods("readonly", (loja) => loja.getAll());
const pacoteGuardado = (hash) => noArmazemDosMods("readonly", (loja) => loja.get(String(hash ?? "")));
const guardarOPacote = (pacote) => noArmazemDosMods("readwrite", (loja) => loja.put(pacote));

/** As funções dos MODs no `.wasm` da página (`seele_web::mods`). */
function fronteiraDosMods(w) {
  const codificador = new TextEncoder();
  const decodificador = new TextDecoder();
  const memoria = () => new Uint8Array(w.memory.buffer);
  const saida = () => decodificador.decode(memoria().slice(w.saida_ptr(), w.saida_ptr() + w.saida_len()));
  const texto = (valor) => codificador.encode(valor);
  /** Põe cada bloco na memória do `.wasm`, chama com os pares, e os solta. */
  function comBlocos(blocos, fazer) {
    const postos = [];
    try {
      for (const bytes of blocos) {
        const p = w.alocar(bytes.length);
        memoria().set(bytes, p);
        postos.push([p, bytes.length]);
      }
      return fazer(...postos.flat());
    } finally {
      for (const [p, n] of postos) w.liberar(p, n);
    }
  }
  /** Entrega os pacotes, um arquivo por vez: o comando lê o último (ou todos). */
  function entregar(pacotes) {
    w.pacotes_limpar();
    for (const { hash, arquivos } of pacotes) {
      comBlocos([texto(hash ?? "")], (p, n) => w.pacote_novo(p, n));
      for (const [caminho, bytes] of arquivos ?? []) {
        comBlocos([texto(caminho), bytes], (cp, cn, bp, bn) => w.pacote_arquivo(cp, cn, bp, bn));
      }
    }
  }
  const lido = (codigo) => (codigo === 0 ? { ok: JSON.parse(saida() || "null") } : { falha: JSON.parse(saida()) });
  const pedir = (exportada, pacote, pedido) => {
    entregar(pacote ? [pacote] : []);
    return comBlocos([texto(JSON.stringify(pedido))], (p, n) => exportada(p, n));
  };
  return {
    naTela(pacotes) {
      entregar(pacotes);
      w.mods_na_tela();
      return JSON.parse(saida());
    },
    codigo: (pacote, pedido) => lido(pedir(w.mod_codigo, pacote, pedido)),
    midia: (pacote, pedido) => lido(pedir(w.mod_midia, pacote, pedido)),
    /** Os bytes crus do som, como o `tauri::ipc::Response` do desktop. */
    som(pacote, pedido) {
      if (pedir(w.mod_som, pacote, pedido) !== 0) return { falha: JSON.parse(saida()) };
      return { ok: memoria().slice(w.saida_ptr(), w.saida_ptr() + w.saida_len()) };
    },
    midiaDoServidor: (base64, uso) =>
      lido(comBlocos([texto(base64), texto(uso)], (tp, tn, up, un) => w.mod_midia_do_servidor(tp, tn, up, un))),
    endereco: () => (w.catalogo_endereco(), saida()),
    lerOCatalogo: (catalogo) => lido(comBlocos([catalogo.bytes, texto(catalogo.assinatura)], (...pares) => w.catalogo_ler(...pares))),
    planejar(catalogo, revogacoes, pedido) {
      const blocos = [catalogo.bytes, texto(catalogo.assinatura), revogacoes.bytes, texto(revogacoes.assinatura), texto(JSON.stringify(pedido))];
      return lido(comBlocos(blocos, (...pares) => w.catalogo_planejar(...pares)));
    },
    conferir(arquivos, hash) {
      entregar([{ hash: "", arquivos }]);
      return lido(comBlocos([texto(hash)], (p, n) => w.catalogo_conferir(p, n)));
    },
    // O seletor do MOD e os escolhidos: as regras e o guarda moram no `.wasm`
    // (`seele_sessao::escolhidos`), e os bytes, na página.
    regrasDoSeletor: (pedido) => lido(comBlocos([texto(JSON.stringify(pedido))], (p, n) => w.escolha_regras(p, n))).ok,
    guardarOEscolhido: (pedido, comeco) =>
      lido(comBlocos([texto(JSON.stringify(pedido)), comeco], (pp, pn, cp, cn) => w.escolha_guardar(pp, pn, cp, cn))),
    pedacoDoEscolhido: (pedido) => lido(comBlocos([texto(JSON.stringify(pedido))], (p, n) => w.escolha_pedaco(p, n))),
    soltarOEscolhido: (pedido) => lido(comBlocos([texto(JSON.stringify(pedido))], (p, n) => w.escolha_soltar(p, n))).ok,
    tirarOEscolhido: (pedido) => lido(comBlocos([texto(JSON.stringify(pedido))], (p, n) => w.escolha_tirar(p, n))),
    soltarAGeracao: (geracao) =>
      lido(comBlocos([texto(JSON.stringify({ geracao }))], (p, n) => w.escolhas_soltar_geracao(p, n))).ok,
    base64De: (bytes) => (comBlocos([bytes], (p, n) => w.base64_de(p, n)), saida()),
    // As imagens pelo volume: a resposta aos pedaços, e o prazo. O pedido
    // sai pela sessão (`sessao.pedidoDeImagemDeMod`), no número que ela
    // negociou: esta instância não tem ligação.
    prazoDaImagem: () => (w.volume_prazo(), JSON.parse(saida())),
    respostaNova: () => w.volume_resposta_nova(),
    respostaChegou: (alca, pedaco) => comBlocos([pedaco], (p, n) => w.volume_resposta_chegou(alca, p, n)),
    respostaAcabou: (alca, { imagem, viva, uso }) =>
      lido(comBlocos([texto(uso ?? "")], (p, n) => w.volume_resposta_acabou(alca, imagem ? 1 : 0, viva ? 1 : 0, p, n))),
  };
}

/** Os bytes dos arquivos escolhidos para os MODs, pelo número que o `.wasm` deu. */
const BYTES_DOS_ESCOLHIDOS = new Map();

/** A sessão `geracao` acabou: os escolhidos dela saem, e os bytes com eles. */
async function soltarOsEscolhidosDa(geracao) {
  for (const numero of (await osModsDaPagina()).soltarAGeracao(geracao) ?? []) BYTES_DOS_ESCOLHIDOS.delete(numero);
}

/** A geração `geracao` é a da sessão de pé (o `recusar_se_morta`, sem lançar)? */
function geracaoViva(geracao) {
  const sessao = sessaoDaPonte.atual;
  return Boolean(sessao && !sessao.acabou && geracao && sessao.geracao === geracao);
}

/** O bloco em que os bytes de uma imagem sobem: o `BLOCK_LEN` dos anexos. */
const BLOCO_DA_IMAGEM = 64 * 1024;

/**
 * **Uma imagem de MOD pelo volume**: o fluxo bidirecional próprio, como o
 * `imagem_de_mod` do núcleo. Sobe o pedido (e os bytes, num envio), fecha a
 * ida, lê a resposta inteira pelo `.wasm`, e a entrega a `acabar`, que diz o
 * que ela é. No prazo do desktop; a falha do transporte vem em texto, como o
 * desktop diz o erro dele ao MOD.
 *
 * **A resposta é lida mesmo quando a ida falha.** O servidor que recusa
 * responde e para de ler o que chega (`STOP_SENDING`), e o `close()` da página
 * rejeita por isso; o desktop fecha a ida sem esperar e lê a recusa. Aqui, o
 * erro da ida só vale quando a resposta não vem.
 */
async function transferirAImagem(sessao, mods, pedido, corpo, acabar) {
  const prazo = mods.prazoDaImagem();
  const alca = mods.respostaNova();
  const comoTexto = (falha) => (typeof falha === "string" ? falha : String(falha?.message ?? falha));
  let daIda = null;
  const transferir = async () => {
    const fluxo = await sessao.abrirUmFluxoDeImagem();
    const escritor = fluxo.writable.getWriter();
    try {
      await escritor.write(pedido);
      for (let inicio = 0; corpo && inicio < corpo.length; inicio += BLOCO_DA_IMAGEM) {
        await escritor.write(corpo.subarray(inicio, inicio + BLOCO_DA_IMAGEM));
      }
      await escritor.close();
    } catch (falha) {
      daIda = comoTexto(falha);
    }
    const leitor = fluxo.readable.getReader();
    for (;;) {
      const { value, done } = await leitor.read();
      if (done) break;
      mods.respostaChegou(alca, value);
    }
  };
  try {
    await comPrazo(transferir(), prazo.ms, prazo.motivo);
  } catch (falha) {
    // A resposta que não acabou é esquecida pelo `.wasm` do mesmo jeito.
    mods.respostaAcabou(alca, { imagem: false, viva: false });
    throw { Recusado: { motivo: daIda ?? comoTexto(falha) } };
  }
  const feito = acabar(alca);
  if (daIda && feito.falha?.Recusado?.motivo === "incompleto") return { falha: { Recusado: { motivo: daIda } } };
  return feito;
}

// ------------------------------------------------- as imagens do perfil (0.19)

/**
 * **As imagens de perfil já lidas, pelo hash** (`perfil_imagem_ler`): o hash é
 * o endereço, e a imagem sob ele não muda nunca — a segunda leitura não toca a
 * rede. Com teto em bytes, como o cache do desktop (`seele_ffi::perfis`,
 * 64 MiB): passou, sai a mais antiga.
 */
const IMAGENS_DO_PERFIL_LIDAS = new Map();
const TETO_DAS_IMAGENS_DO_PERFIL_LIDAS = 64 * 1024 * 1024;
let bytesDasImagensDoPerfilLidas = 0;

function guardarAImagemDoPerfil(hash, url, tamanho) {
  if (IMAGENS_DO_PERFIL_LIDAS.has(hash)) return;
  IMAGENS_DO_PERFIL_LIDAS.set(hash, { url, tamanho });
  bytesDasImagensDoPerfilLidas += tamanho;
  for (const [velho, { tamanho: dele }] of IMAGENS_DO_PERFIL_LIDAS) {
    if (bytesDasImagensDoPerfilLidas <= TETO_DAS_IMAGENS_DO_PERFIL_LIDAS || velho === hash) break;
    IMAGENS_DO_PERFIL_LIDAS.delete(velho);
    bytesDasImagensDoPerfilLidas -= dele;
  }
}

/** O tipo de mídia pelos primeiros bytes (o `.wasm` já conferiu que é um dos quatro). */
function tipoDaImagemDoPerfil(bytes) {
  if (bytes[0] === 0x89 && bytes[1] === 0x50) return "image/png";
  if (bytes[0] === 0xff && bytes[1] === 0xd8) return "image/jpeg";
  if (bytes[0] === 0x47 && bytes[1] === 0x49) return "image/gif";
  return "image/webp";
}

/**
 * **Um fluxo de imagem de perfil**: o pedido (e, num envio, os bytes atrás
 * dele), a resposta inteira, e o desfecho pelo `.wasm` da sessão. A recusa do
 * servidor volta como o `ErroDoPerfil` do desktop; o prazo, como `SemResposta`.
 */
async function transferirAImagemDoPerfil(sessao, pedido, corpo, hash) {
  const perfil = sessao.perfil;
  const prazo = perfil.prazo();
  const alca = perfil.respostaNova();
  const transferir = async () => {
    const fluxo = await sessao.abrirUmFluxoDeImagem();
    const escritor = fluxo.writable.getWriter();
    try {
      await escritor.write(pedido);
      for (let inicio = 0; corpo && inicio < corpo.length; inicio += BLOCO_DA_IMAGEM) {
        await escritor.write(corpo.subarray(inicio, inicio + BLOCO_DA_IMAGEM));
      }
      await escritor.close();
    } catch (falha) {
      // A recusa do servidor para de ler o que chega; a resposta ainda vem.
      console.warn("ponte: a ida da imagem do perfil parou:", falha);
    }
    const leitor = fluxo.readable.getReader();
    for (;;) {
      const { value, done } = await leitor.read();
      if (done) break;
      perfil.respostaChegou(alca, value);
    }
  };
  try {
    await comPrazo(transferir(), prazo.ms, prazo.motivo);
  } catch (falha) {
    perfil.acabou(alca, false, "");
    console.warn("ponte: o fluxo da imagem do perfil não acabou:", falha);
    throw "SemResposta";
  }
  const feito = perfil.acabou(alca, sessaoDaPonte.atual === sessao && !sessao.acabou, hash ?? "");
  if (feito.falha) throw feito.falha;
  return feito.bytes;
}

// ----------------------------------------------- o passo de recorte (1.0.1)
//
// **Escolher a foto ou a capa são dois passos**, como no desktop
// (`recorte.rs`): `escolher_imagem_para_recortar` abre o seletor, confere a
// imagem como num envio e devolve a **prévia** dela, dentro de um teto; os
// bytes inteiros ficam aqui, sob uma alça. O diálogo (`camada-recorte.js`)
// devolve a alça e o pedaço escolhido, e `enviar_imagem_do_perfil` ou
// `guardar_imagem_do_perfil_padrao` recortam a imagem inteira pelo `.wasm`
// (`perfil_recortar`, o mesmo código do desktop) e seguem pelo caminho de
// sempre. Uma por vez: escolher outra solta a anterior.

const IMAGEM_A_RECORTAR = { proxima: 0, alca: 0, bytes: null };

/** O teto do arquivo de uma imagem de perfil (`seele_proto::perfil::TETO_DA_IMAGEM`). */
const TETO_DA_IMAGEM_DO_PERFIL = 10 * 1024 * 1024;

/** Os bytes da alça, que deixam de esperar; `null` para a alça de uma imagem que já saiu. */
function tirarAImagemARecortar(alca) {
  if (!IMAGEM_A_RECORTAR.bytes || IMAGEM_A_RECORTAR.alca !== alca) return null;
  const bytes = IMAGEM_A_RECORTAR.bytes;
  IMAGEM_A_RECORTAR.bytes = null;
  return bytes;
}

/**
 * `escolher_imagem_para_recortar`: o seletor dentro do gesto, a conferência
 * pelos bytes (até 10 MiB; o HEIC nomeado) antes de o diálogo abrir, e a
 * prévia. Desistir do seletor devolve `escolheu: false`, como no desktop.
 */
async function escolherAImagemParaRecortar() {
  const arquivo = await escolherUmaImagem();
  if (!arquivo) return { escolheu: false, alca: 0, previa: "", largura: 0, altura: 0, animada: false };
  // O tamanho antes de ler: dez megabytes a mais na memória por nada.
  if (arquivo.size > TETO_DA_IMAGEM_DO_PERFIL) throw { ImagemGrandeDemais: { limite_bytes: TETO_DA_IMAGEM_DO_PERFIL } };
  let bytes;
  try {
    bytes = new Uint8Array(await arquivo.arrayBuffer());
  } catch {
    throw "ArquivoIlegivel";
  }
  const lida = (await regraDoPadrao()).previaDoRecorte(bytes);
  if (lida.falha) throw lida.falha;
  IMAGEM_A_RECORTAR.proxima += 1;
  IMAGEM_A_RECORTAR.alca = IMAGEM_A_RECORTAR.proxima;
  IMAGEM_A_RECORTAR.bytes = bytes;
  return {
    escolheu: true,
    alca: IMAGEM_A_RECORTAR.alca,
    previa: dataUriDe(lida.previa, tipoDaImagemDoPerfil(lida.previa)),
    largura: lida.largura,
    altura: lida.altura,
    animada: lida.animada,
  };
}

/** Um número do recorte como o `.wasm` o lê: inteiro, sem sinal. */
function inteiroDoRecorte(valor) {
  const numero = Math.trunc(Number(valor));
  return Number.isFinite(numero) && numero > 0 ? Math.min(numero, 0xffffffff) : 0;
}

/**
 * **A imagem que espera sob a `alca`, recortada e do tamanho em que aparece**
 * (`reducao::imagem_do_perfil_recortada`: o pedaço, e depois o teto de sempre
 * — a capa em até 1280 × 720, a foto em até 512). `Mudou` para a alça de uma
 * imagem que já saiu.
 */
async function recortarAImagemQueEspera(lado, alca, recorte) {
  const inteira = tirarAImagemARecortar(alca);
  if (!inteira) throw "Mudou";
  const pedaco = {
    x: inteiroDoRecorte(recorte?.x),
    y: inteiroDoRecorte(recorte?.y),
    largura: inteiroDoRecorte(recorte?.largura),
    altura: inteiroDoRecorte(recorte?.altura),
  };
  const recortada = (await regraDoPadrao()).recortar(lado === "Capa", pedaco, inteira);
  if (recortada.falha) throw recortada.falha;
  return recortada.bytes;
}

/**
 * `enviar_imagem_do_perfil`: a imagem que espera sob a `alca`, recortada, e a
 * subida. A foto nova também vira o ícone nativo (`perfil_icone` →
 * `minha_imagem`), para quem ainda usa a 0.18 ver o mesmo rosto — como o
 * desktop.
 */
async function enviarAImagemDoPerfil(lado, alca, recorte) {
  // A sessão do pedido só vale na parte síncrona do atendimento.
  const sessao = sessaoDaPonte.atual;
  if (!sessao) throw "NotConnected";
  // **Sobe o pedaço escolhido, do tamanho em que aparece**, e não o arquivo:
  // quem recebe uma capa em 4K paga por ela, e os clientes de antes desta
  // regra não a reduzem ao mostrar.
  const bytes = await recortarAImagemQueEspera(lado, alca, recorte);
  const montado = sessao.perfil.enviar(lado, bytes);
  if (montado.falha) throw montado.falha;
  await transferirAImagemDoPerfil(sessao, montado.pedido, bytes, "");
  let iconeNativo = false;
  if (lado === "Foto") {
    const icone = sessao.perfil.icone(bytes);
    if (icone.png) {
      try {
        await pelaSessaoDe(sessao, "minha_imagem")({ icone: Array.from(icone.png) });
        iconeNativo = true;
      } catch (falha) {
        console.warn("ponte: a foto do perfil subiu, mas o ícone nativo para os clientes 0.18 não saiu:", falha);
      }
    } else {
      console.warn("ponte: a foto do perfil subiu, mas não virou um ícone nativo: os clientes 0.18 seguem vendo o de antes");
    }
  }
  return { icone_nativo: iconeNativo };
}

/**
 * `aplicar_imagem_recortada_do_server` (2.0.2): a imagem que espera sob a
 * `alca`, recortada no pedaço da moldura quadrada e virada num ícone que cabe,
 * e o `SetServerIcon` de sempre. A conta é a do desktop
 * (`recorte::icone_do_servidor`), pelo mesmo código no `.wasm`: o recorte da
 * foto do perfil (`perfil_recortar`, até 512) e a escada do ícone
 * (`perfil_icone`, até 256 px e 8 KiB). O escolher é o mesmo da foto
 * (`escolherAImagemParaRecortar`).
 */
async function aplicarAImagemRecortadaDoServidor(alca, recorte) {
  // A sessão do pedido só vale na parte síncrona do atendimento.
  const sessao = sessaoDaPonte.atual;
  if (!sessao) throw "NotConnected";
  // A imagem inteira continua aqui para a versão animada: o recorte da foto
  // abaixo a tira da espera.
  const inteira = IMAGEM_A_RECORTAR.alca === alca ? IMAGEM_A_RECORTAR.bytes : null;
  const pedaco = await recortarAImagemQueEspera("Foto", alca, recorte);
  const icone = sessao.perfil.icone(pedaco);
  if (!icone.png) throw "IconNotAPicture";
  // A versão animada (protocolo 18, «GIF se mexe em todo lugar»), como no
  // desktop: só num servidor que a entende, e só de uma imagem que anima. O
  // recorte é o mesmo pedaço, de cada quadro da imagem inteira, pelo `.wasm`.
  let animado = null;
  if (inteira && (await pelaSessaoDe(sessao, "fala_o_banner")({})) === true) {
    const recortado = (await regraDoPadrao()).recortarOIconeAnimado({
      x: inteiroDoRecorte(recorte?.x),
      y: inteiroDoRecorte(recorte?.y),
      largura: inteiroDoRecorte(recorte?.largura),
      altura: inteiroDoRecorte(recorte?.altura),
    }, inteira);
    if (recortado.falha) throw recortado.falha;
    animado = recortado.bytes;
  }
  await pelaSessaoDe(sessao, "aplicar_icone_do_server")({ icone: Array.from(icone.png) });
  // O PNG continua sendo o ícone; o GIF é a versão animada dele, e a ordem
  // entre os dois não importa ao servidor.
  if (animado) {
    const montado = sessao.perfil.iconeAnimadoEnviar(icone.png, animado);
    if (montado.falha) throw montado.falha;
    await transferirAImagemDoPerfil(sessao, montado.pedido, animado, "");
  }
  return null;
}

/** `icone_animado_do_servidor`: os bytes da versão animada do ícone, pelo hash, no cache das imagens de perfil. */
async function lerOIconeAnimadoDoServidor(hash) {
  if (typeof hash !== "string") throw "Mudou";
  const guardada = IMAGENS_DO_PERFIL_LIDAS.get(hash);
  if (guardada) return guardada.url;
  const sessao = sessaoDaPonte.atual;
  if (!sessao) throw "NotConnected";
  const montado = sessao.perfil.iconeAnimadoLer(hash);
  if (montado.falha) throw montado.falha;
  const lidos = await transferirAImagemDoPerfil(sessao, montado.pedido, null, hash);
  const reduzida = sessao.perfil.iconeAnimadoParaAJanela(lidos);
  if (reduzida.falha) throw reduzida.falha;
  const bytes = reduzida.bytes;
  const url = `data:${tipoDaImagemDoPerfil(bytes)};base64,${(await osModsDaPagina()).base64De(bytes)}`;
  guardarAImagemDoPerfil(hash, url, bytes.length);
  return url;
}

// ------------------------------------------- o banner do servidor (18)
//
// **O banner viaja pelo caminho da capa** (protocolo 18, SEELE 2.0.2): a
// escolha é a do recorte (`escolher_banner_para_recortar` é o mesmo seletor),
// o pedaço 3:1 é recortado e reduzido pelo `.wasm` (`banner_recortar`, o
// código do desktop), e os bytes sobem e descem pelo fluxo de imagem. O
// retrato traz só a referência (`banner_do_servidor.hash`).

/** Os banners já lidos, pelo hash: o mesmo cache das imagens de perfil. */
async function lerOBannerDoServidor(hash) {
  if (typeof hash !== "string") throw "Mudou";
  const guardada = IMAGENS_DO_PERFIL_LIDAS.get(hash);
  if (guardada) return guardada.url;
  const sessao = sessaoDaPonte.atual;
  if (!sessao) throw "NotConnected";
  const montado = sessao.perfil.bannerLer(hash);
  if (montado.falha) throw montado.falha;
  const lidos = await transferirAImagemDoPerfil(sessao, montado.pedido, null, hash);
  const reduzida = sessao.perfil.bannerParaAJanela(lidos);
  if (reduzida.falha) throw reduzida.falha;
  const bytes = reduzida.bytes;
  const url = `data:${tipoDaImagemDoPerfil(bytes)};base64,${(await osModsDaPagina()).base64De(bytes)}`;
  guardarAImagemDoPerfil(hash, url, bytes.length);
  return url;
}

/** `enviar_banner_do_servidor`: a imagem que espera sob a `alca`, recortada em 3:1, e a subida. */
async function enviarOBannerDoServidor(alca, recorte) {
  // A sessão do pedido só vale na parte síncrona do atendimento.
  const sessao = sessaoDaPonte.atual;
  if (!sessao) throw "NotConnected";
  const inteira = tirarAImagemARecortar(alca);
  if (!inteira) throw "Mudou";
  const pedaco = {
    x: inteiroDoRecorte(recorte?.x),
    y: inteiroDoRecorte(recorte?.y),
    largura: inteiroDoRecorte(recorte?.largura),
    altura: inteiroDoRecorte(recorte?.altura),
  };
  const recortado = (await regraDoPadrao()).recortarOBanner(pedaco, inteira);
  if (recortado.falha) throw recortado.falha;
  const montado = sessao.perfil.bannerEnviar(recortado.bytes);
  if (montado.falha) throw montado.falha;
  await transferirAImagemDoPerfil(sessao, montado.pedido, recortado.bytes, "");
  return null;
}

// ------------------------------------------------------- o perfil padrão
//
// **O «Seu perfil» da tela inicial, guardado nesta origem** (0.19, «Padrão +
// ajuste por servidor»; o desktop o guarda em `perfil_padrao.rs`). No
// IndexedDB, como a identidade (`identidade-web.js`), e nunca no
// `localStorage`: são até duas imagens de 10 MiB. Três lojas: `padrao` (os
// textos validados, a revisão e o endereço de cada imagem), `imagens` (os
// bytes, pelo SHA-256 — o endereço do servidor) e `servidores` (por impressão:
// se segue o padrão, a revisão aplicada e a assinatura). A regra dos textos e
// das imagens é a do servidor, pelo `.wasm` (`perfil_validar`,
// `perfil_conferir`), sem sessão.

const BANCO_DO_PADRAO = Object.freeze({ nome: "seele-perfil-padrao", versao: 1, lojas: ["padrao", "imagens", "servidores"] });

/** Uma transação nas `lojas`; `fazer` devolve um pedido (o resultado dele volta) ou um valor. */
function noBancoDoPadrao(lojas, modo, fazer) {
  return new Promise((resolver, recusar) => {
    let abertura;
    try {
      abertura = indexedDB.open(BANCO_DO_PADRAO.nome, BANCO_DO_PADRAO.versao);
    } catch (falha) {
      recusar(falha);
      return;
    }
    abertura.onupgradeneeded = () => {
      const banco = abertura.result;
      for (const loja of BANCO_DO_PADRAO.lojas) if (!banco.objectStoreNames.contains(loja)) banco.createObjectStore(loja);
    };
    abertura.onerror = () => recusar(abertura.error);
    abertura.onsuccess = () => {
      const banco = abertura.result;
      let transacao;
      let devolvido;
      try {
        transacao = banco.transaction(lojas, modo);
        devolvido = fazer(...lojas.map((loja) => transacao.objectStore(loja)));
      } catch (falha) {
        banco.close();
        recusar(falha);
        return;
      }
      transacao.oncomplete = () => {
        banco.close();
        resolver(devolvido instanceof IDBRequest ? devolvido.result : devolvido);
      };
      transacao.onerror = transacao.onabort = () => {
        banco.close();
        recusar(transacao.error);
      };
    };
  });
}

/** O padrão vazio: revisão zero é «nunca salvo». */
const PADRAO_VAZIO = Object.freeze({
  revisao: 0, nome_exibido: "", pronomes: "", status: "", bio: "", cor: "#f2521f", efeito: "Nenhum", foto: null, capa: null,
});

async function padraoGuardado() {
  return (await noBancoDoPadrao(["padrao"], "readonly", (loja) => loja.get("padrao"))) ?? { ...PADRAO_VAZIO };
}

/** As exportações do `.wasm` que valem o perfil sem sessão. */
async function regraDoPadrao() {
  const w = (await carregarOWasmDaPagina()).instancia.exports;
  const memoria = () => new Uint8Array(w.memory.buffer);
  const saida = () => new TextDecoder().decode(memoria().slice(w.saida_ptr(), w.saida_ptr() + w.saida_len()));
  const com = (bytes, fazer) => {
    const p = w.alocar(bytes.length);
    memoria().set(bytes, p);
    try {
      return fazer(p, bytes.length);
    } finally {
      w.liberar(p, bytes.length);
    }
  };
  return {
    validar(entrada) {
      const codigo = com(new TextEncoder().encode(JSON.stringify(entrada)), (p, n) => w.perfil_validar(p, n));
      return codigo === 0 ? { ok: JSON.parse(saida()) } : { falha: JSON.parse(saida()) };
    },
    conferir(bytes) {
      const codigo = com(bytes, (p, n) => w.perfil_conferir(p, n));
      return codigo === 0 ? { tipo: saida() } : { falha: JSON.parse(saida()) };
    },
    /** A imagem reduzida ao lugar em que aparece (a mesma conta do desktop), sem sessão. */
    paraAJanela(capa, bytes) {
      const codigo = com(bytes, (p, n) => w.perfil_para_a_janela(capa ? 1 : 0, p, n));
      return codigo === 0
        ? { bytes: memoria().slice(w.saida_ptr(), w.saida_ptr() + w.saida_len()) }
        : { falha: JSON.parse(saida()) };
    },
    /**
     * A prévia do passo de recorte (a mesma do desktop, `recorte.rs`): as
     * medidas da imagem inteira, se é animação, e os bytes da prévia.
     */
    previaDoRecorte(bytes) {
      const codigo = com(bytes, (p, n) => w.perfil_previa_do_recorte(p, n));
      if (codigo !== 0) return { falha: JSON.parse(saida()) };
      const tudo = memoria().slice(w.saida_ptr(), w.saida_ptr() + w.saida_len());
      const cabeca = new DataView(tudo.buffer, 0, 9);
      return {
        largura: cabeca.getUint32(0, true),
        altura: cabeca.getUint32(4, true),
        animada: cabeca.getUint8(8) !== 0,
        previa: tudo.subarray(9),
      };
    },
    /** O banner recortado em 3:1 e reduzido pelo degrau que cabe (a mesma conta do desktop), sem sessão. */
    recortarOBanner(recorte, bytes) {
      const codigo = com(bytes, (p, n) =>
        w.banner_recortar(recorte.x, recorte.y, recorte.largura, recorte.altura, p, n));
      return codigo === 0
        ? { bytes: memoria().slice(w.saida_ptr(), w.saida_ptr() + w.saida_len()) }
        : { falha: JSON.parse(saida()) };
    },
    /**
     * A versão animada do ícone do servidor, recortada em até 256 px (a mesma
     * conta do desktop), sem sessão. `bytes: null` para a imagem parada.
     */
    recortarOIconeAnimado(recorte, bytes) {
      const codigo = com(bytes, (p, n) =>
        w.icone_animado_recortar(recorte.x, recorte.y, recorte.largura, recorte.altura, p, n));
      if (codigo === 2) return { bytes: null };
      return codigo === 0
        ? { bytes: memoria().slice(w.saida_ptr(), w.saida_ptr() + w.saida_len()) }
        : { falha: JSON.parse(saida()) };
    },
    /** A imagem recortada e dentro do teto do lado (a mesma conta do desktop), sem sessão. */
    recortar(capa, recorte, bytes) {
      const codigo = com(bytes, (p, n) =>
        w.perfil_recortar(capa ? 1 : 0, recorte.x, recorte.y, recorte.largura, recorte.altura, p, n));
      return codigo === 0
        ? { bytes: memoria().slice(w.saida_ptr(), w.saida_ptr() + w.saida_len()) }
        : { falha: JSON.parse(saida()) };
    },
  };
}

/** O SHA-256 em hexadecimal: o endereço com que o servidor guarda a imagem. */
async function hashDaImagemDoPadrao(bytes) {
  const digerido = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return [...digerido].map((b) => b.toString(16).padStart(2, "0")).join("");
}

function dataUriDe(bytes, tipo) {
  let binario = "";
  for (let i = 0; i < bytes.length; i += 0x8000) binario += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return `data:${tipo};base64,${btoa(binario)}`;
}

/**
 * **A imagem de um perfil reduzida ao lugar em que aparece**, pela conta do
 * desktop (`reducao::imagem_do_perfil_para_a_janela`): a capa em até 1280 × 720
 * e a foto em até 512. Uma imagem grande ia à tela e ao servidor do tamanho que
 * a pessoa escolheu, e uma capa em 4K deixava tudo lento (relato de 10/11/2026).
 * Lança `TipoRecusado` para o que não decodifica ou tem pixels demais.
 */
async function reduzirAImagemDoPerfil(lado, bytes) {
  const capa = lado === "capa" || lado === "Capa";
  const reduzida = (await regraDoPadrao()).paraAJanela(capa, bytes);
  if (reduzida.falha) throw reduzida.falha;
  return reduzida.bytes;
}

/** As imagens do padrão já prontas para a tela, pelo hash: reduzir é decodificar, e a tela pede o padrão a cada gravação. */
const IMAGENS_DO_PADRAO_NA_TELA = new Map();

/** `perfil_padrao`: os textos, a revisão e as imagens em `data:`, reduzidas ao lugar em que aparecem. */
async function perfilPadraoNaOrigem() {
  const padrao = await padraoGuardado();
  const naTela = { ...padrao };
  const vivas = new Set();
  for (const lado of ["foto", "capa"]) {
    const imagem = padrao[lado];
    if (!imagem) continue;
    vivas.add(imagem.hash);
    let url = IMAGENS_DO_PADRAO_NA_TELA.get(imagem.hash);
    if (url === undefined) {
      const guardada = await noBancoDoPadrao(["imagens"], "readonly", (loja) => loja.get(imagem.hash));
      if (!guardada) console.warn(`ponte: a ${lado} do perfil padrão sumiu do armazém desta origem`);
      url = "";
      if (guardada) {
        try {
          const reduzida = await reduzirAImagemDoPerfil(lado, guardada);
          url = dataUriDe(reduzida, tipoDaImagemDoPerfil(reduzida));
        } catch (falha) {
          // O que foi guardado antes desta regra e não reduz não vai à tela, e fica dito.
          console.warn(`ponte: a ${lado} do perfil padrão não pôde ser reduzida para a tela:`, falha);
        }
      }
      IMAGENS_DO_PADRAO_NA_TELA.set(imagem.hash, url);
    }
    naTela[lado] = { ...imagem, url };
  }
  for (const hash of IMAGENS_DO_PADRAO_NA_TELA.keys()) {
    if (!vivas.has(hash)) IMAGENS_DO_PADRAO_NA_TELA.delete(hash);
  }
  return naTela;
}

/** `gravar_perfil_padrao`: validado pela regra do servidor; a revisão sobe só quando algo mudou. */
async function gravarOPerfilPadraoNaOrigem(entrada) {
  const lido = (await regraDoPadrao()).validar(entrada ?? {});
  if (lido.falha) throw lido.falha;
  const validada = lido.ok;
  const padrao = await padraoGuardado();
  const campos = ["nome_exibido", "pronomes", "status", "bio", "cor", "efeito"];
  if (padrao.revisao > 0 && campos.every((k) => padrao[k] === validada[k])) return perfilPadraoNaOrigem();
  const novo = { ...padrao, ...Object.fromEntries(campos.map((k) => [k, validada[k]])), revisao: padrao.revisao + 1 };
  try {
    await noBancoDoPadrao(["padrao"], "readwrite", (loja) => loja.put(novo, "padrao"));
  } catch (falha) {
    console.warn("ponte: o perfil padrão não foi gravado nesta origem:", falha);
    throw "NaoGravei";
  }
  return perfilPadraoNaOrigem();
}

/** Troca (ou tira, com `null`) a imagem de um lado, e apaga a velha que ficou sem uso. */
async function trocarAImagemDoPadrao(lado, imagem, bytes) {
  const chave = lado === "Capa" ? "capa" : "foto";
  try {
    await noBancoDoPadrao(["padrao", "imagens"], "readwrite", (padroes, imagens) => {
      const pedido = padroes.get("padrao");
      pedido.onsuccess = () => {
        const padrao = pedido.result ?? { ...PADRAO_VAZIO };
        const antes = padrao[chave];
        if (!antes && !imagem) return;
        if (imagem) imagens.put(bytes, imagem.hash);
        const novo = { ...padrao, [chave]: imagem, revisao: padrao.revisao + 1 };
        padroes.put(novo, "padrao");
        const outro = novo[chave === "foto" ? "capa" : "foto"];
        if (antes && antes.hash !== imagem?.hash && outro?.hash !== antes.hash) imagens.delete(antes.hash);
      };
      return null;
    });
  } catch (falha) {
    console.warn("ponte: a imagem do perfil padrão não foi gravada nesta origem:", falha);
    throw "NaoGravei";
  }
}

/**
 * A assinatura do perfil da conta (`PerfilCompleto` das listas): os textos e o
 * sha256 de cada imagem. É por ela que a página sabe que já aplicou este perfil.
 */
function assinaturaDoPerfilDaConta(perfil) {
  return JSON.stringify([
    perfil.nome_exibido ?? "", perfil.pronomes ?? "", perfil.status ?? "", perfil.bio ?? "",
    String(perfil.cor ?? "").toLowerCase(), perfil.efeito ?? "", perfil.foto?.sha256 ?? null, perfil.capa?.sha256 ?? null,
  ]);
}

/**
 * **Logou, traz o perfil** (pedido do dono de 05/12: entrou na conta pelo
 * navegador e não veio nem o nome, nem a foto). O perfil da conta
 * (`PerfilCompleto`, a forma do `perfil` das respostas das listas do `.wasm`)
 * vira o padrão desta origem: os textos pela regra do servidor, e cada imagem
 * que a origem ainda não tem pelo sha256 vem de `abrirImagem(imagem)` (o cofre
 * da conta, aberto e conferido em `conta-web.js`) e é conferida de novo aqui.
 *
 * Só quando o perfil da conta mudou desde a última vez que esta origem o
 * aplicou (a assinatura fica em `padrao/da-conta`): o que a pessoa ajustou aqui
 * depois não é desfeito a cada sincronia. O perfil feito só do nome antigo (o
 * do app 2.0.1, revisão zero) troca só o nome. Uma imagem que não veio deixa a
 * de antes e a assinatura sem gravar: a próxima rodada tenta de novo.
 *
 * Devolve `true` quando o padrão mudou (a tela relê, pelo
 * `seele://perfil-padrao-da-conta`).
 */
async function aplicarOPerfilDaContaNaOrigem(perfil, abrirImagem) {
  if (!perfil || typeof perfil !== "object") return false;
  const assinatura = assinaturaDoPerfilDaConta(perfil);
  const jaAplicada = await noBancoDoPadrao(["padrao"], "readonly", (loja) => loja.get("da-conta"));
  if (jaAplicada === assinatura) return false;
  const padrao = await padraoGuardado();
  const regra = await regraDoPadrao();
  const campos = ["nome_exibido", "pronomes", "status", "bio", "cor", "efeito"];
  const soONome = !(perfil.revisao > 0);
  const lido = regra.validar(Object.fromEntries(campos.map((k) => [k, soONome && k !== "nome_exibido" ? padrao[k] : perfil[k]])));
  if (lido.falha) {
    console.warn("ponte: o perfil da conta não passou pela regra do servidor:", lido.falha);
    return false;
  }
  const novo = { ...padrao, ...Object.fromEntries(campos.map((k) => [k, lido.ok[k]])) };
  const chegaram = new Map();
  let completo = true;
  if (!soONome) {
    for (const lado of ["foto", "capa"]) {
      const daConta = perfil[lado];
      if (!daConta) {
        novo[lado] = null;
        continue;
      }
      const hash = String(daConta.sha256 ?? "").toLowerCase();
      if (padrao.foto?.hash === hash || padrao.capa?.hash === hash) {
        novo[lado] = padrao.foto?.hash === hash ? padrao.foto : padrao.capa;
        continue;
      }
      try {
        const { bytes } = await abrirImagem(daConta);
        const conferido = regra.conferir(bytes);
        if (conferido.falha) throw conferido.falha;
        if ((await hashDaImagemDoPadrao(bytes)) !== hash) throw "sha256";
        chegaram.set(hash, bytes);
        novo[lado] = { hash, tipo: conferido.tipo, bytes: bytes.length };
      } catch (falha) {
        console.warn(`ponte: a ${lado} do perfil da conta não veio:`, falha);
        completo = false;
      }
    }
  }
  const mudou = campos.some((k) => padrao[k] !== novo[k]) || padrao.foto?.hash !== novo.foto?.hash || padrao.capa?.hash !== novo.capa?.hash;
  if (mudou) novo.revisao = padrao.revisao + 1;
  try {
    await noBancoDoPadrao(["padrao", "imagens"], "readwrite", (padroes, imagens) => {
      for (const [hash, bytes] of chegaram) imagens.put(bytes, hash);
      if (mudou) padroes.put(novo, "padrao");
      for (const antes of [padrao.foto, padrao.capa]) {
        if (antes && antes.hash !== novo.foto?.hash && antes.hash !== novo.capa?.hash) imagens.delete(antes.hash);
      }
      if (completo) padroes.put(assinatura, "da-conta");
      return null;
    });
  } catch (falha) {
    console.warn("ponte: o perfil da conta não foi gravado nesta origem:", falha);
    return false;
  }
  // A foto também é o retrato desta origem, como em `guardarAImagemDoPadrao`.
  const foto = novo.foto && chegaram.get(novo.foto.hash);
  if (foto) {
    const png = await encolherAImagem(new Blob([foto], { type: tipoDaImagemDoPerfil(foto) }));
    if (!png || !gravarNaOrigem(CHAVES_DA_ORIGEM.retrato, dataUriDoPng(png))) {
      console.warn("ponte: a foto da conta virou o perfil padrão, mas o retrato desta origem não");
    }
  }
  // E o nome é o apelido desta origem: é ele que o «Seu perfil» da tela
  // inicial escreve (`apelido_local`), como o `levar_o_nome_ao_apelido` do app.
  const nome = novo.nome_exibido.trim();
  if (nome && guardadoNaOrigem(CHAVES_DA_ORIGEM.apelido) !== nome) {
    if (!gravarNaOrigem(CHAVES_DA_ORIGEM.apelido, semQuebras(nome))) console.warn("ponte: o nome da conta não virou o apelido desta origem");
    return true;
  }
  return mudou;
}

/**
 * `guardar_imagem_do_perfil_padrao`: a imagem que espera sob a `alca`,
 * recortada, conferida pela regra do servidor e guardada pelo hash. A foto
 * também vira o retrato desta origem (o ícone nativo que sobe em cada
 * entrada), como no desktop — feito do pedaço escolhido, e não do arquivo.
 */
async function guardarAImagemDoPadrao(lado, alca, recorte) {
  // **Guardada do tamanho em que aparece.** O que fica guardado é o que sobe
  // a cada servidor, e o hash dele é o que diz se o servidor já tem esta
  // imagem: reduzir só na hora de enviar faria os dois nunca baterem.
  const bytes = await recortarAImagemQueEspera(lado, alca, recorte);
  const conferido = (await regraDoPadrao()).conferir(bytes);
  if (conferido.falha) throw conferido.falha;
  const imagem = { hash: await hashDaImagemDoPadrao(bytes), tipo: conferido.tipo, bytes: bytes.length };
  await trocarAImagemDoPadrao(lado, imagem, bytes);
  if (lado === "Foto") {
    const png = await encolherAImagem(new Blob([bytes], { type: tipoDaImagemDoPerfil(bytes) }));
    if (!png || !gravarNaOrigem(CHAVES_DA_ORIGEM.retrato, dataUriDoPng(png))) {
      console.warn("ponte: a foto do perfil padrão foi guardada, mas o retrato desta origem não");
    }
  }
  return null;
}

/** O registro de um servidor (pela impressão); sem registro, não segue. */
async function seguimentoNaOrigem(servidor) {
  const vazio = { servidor, segue: false, revisao_aplicada: 0, assinatura: null };
  if (!servidor) return vazio;
  const guardado = await noBancoDoPadrao(["servidores"], "readonly", (loja) => loja.get(servidor));
  return { ...vazio, ...(guardado ?? {}), servidor };
}

/**
 * `enviar_imagem_do_perfil_padrao`: os bytes guardados, conferidos contra o
 * hash pedido (`Mudou` quando o padrão trocou a imagem), pela subida de
 * `enviarAImagemDoPerfil`, na sessão do pedido.
 */
async function enviarAImagemDoPadrao(sessao, lado, hash) {
  if (!sessao) throw "NotConnected";
  const padrao = await padraoGuardado();
  const imagem = lado === "Capa" ? padrao.capa : padrao.foto;
  if (!imagem || imagem.hash !== hash) throw "Mudou";
  const bytes = await noBancoDoPadrao(["imagens"], "readonly", (loja) => loja.get(hash));
  if (!bytes || (await hashDaImagemDoPadrao(bytes)) !== hash) throw "Mudou";
  const montado = sessao.perfil.enviar(lado, bytes);
  if (montado.falha) throw montado.falha;
  await transferirAImagemDoPerfil(sessao, montado.pedido, bytes, "");
  return null;
}

/** `imagem_do_perfil`: do cache pelo hash, ou pelo fluxo, em `data:`. */
async function lerAImagemDoPerfil({ pessoa, lado, hash }) {
  const guardada = IMAGENS_DO_PERFIL_LIDAS.get(hash);
  if (guardada) return guardada.url;
  const sessao = sessaoDaPonte.atual;
  if (!sessao) throw "NotConnected";
  const montado = sessao.perfil.ler({ pessoa, lado, hash });
  if (montado.falha) throw montado.falha;
  const lidos = await transferirAImagemDoPerfil(sessao, montado.pedido, null, hash);
  // **Reduzida ao lugar em que aparece**, pela mesma conta do desktop: a
  // imagem chega do tamanho que subiu, e uma capa em 4K virava um `data:` de
  // megabytes que deixava a página inteira lenta (relato de 10/11/2026).
  const reduzida = sessao.perfil.paraAJanela(lado === "Capa", lidos);
  if (reduzida.falha) throw reduzida.falha;
  const bytes = reduzida.bytes;
  const url = `data:${tipoDaImagemDoPerfil(bytes)};base64,${(await osModsDaPagina()).base64De(bytes)}`;
  guardarAImagemDoPerfil(hash, url, bytes.length);
  return url;
}

/**
 * **O seletor do navegador**, com o filtro `accept`: o arquivo, ou `null`
 * quando a pessoa desiste. Um por chamada, e tirado da página ao responder.
 */
function abrirOSeletor(accept = "") {
  return new Promise((responder) => {
    const entrada = document.createElement("input");
    entrada.type = "file";
    if (accept) entrada.accept = accept;
    entrada.hidden = true;
    let respondido = false;
    const fim = (valor) => {
      if (respondido) return;
      respondido = true;
      entrada.remove();
      responder(valor);
    };
    entrada.addEventListener("change", () => fim(entrada.files?.[0] ?? null));
    entrada.addEventListener("cancel", () => fim(null));
    document.body.append(entrada);
    entrada.click();
  });
}

/** Quanto do começo de um arquivo escolhido prova o tipo dele (os formatos abrem nos primeiros bytes). */
const COMECO_DO_ESCOLHIDO = 4096;

/** O pacote guardado sob `hash`, ou `null` (dito no console) sem armazém. */
async function pacoteDoArmazem(hash) {
  try {
    return await pacoteGuardado(hash);
  } catch (falha) {
    console.warn("ponte: o armazém dos MODs não abriu:", falha);
    return null;
  }
}

/** Os MODs no `.wasm` desta página. */
async function osModsDaPagina() {
  return fronteiraDosMods((await carregarOWasmDaPagina()).instancia.exports);
}

/**
 * **A geração de um comando de MOD** (`recusar_se_morta` do desktop): zero, ou
 * a de uma sessão que acabou, é recusada com `sessao-encerrada`.
 */
function recusarSeMorta(geracao) {
  const sessao = sessaoDaPonte.atual;
  if (!sessao || sessao.acabou || !geracao || sessao.geracao !== geracao) {
    throw { Recusado: { motivo: "sessao-encerrada" } };
  }
  return sessao;
}

/** Uma busca ao catálogo, com o prazo do desktop: os bytes, ou o texto. */
async function buscarNoCatalogo(url, comoTexto) {
  try {
    const resposta = await fetch(url, {
      signal: AbortSignal.timeout(PRAZO_DO_CATALOGO_MS),
      credentials: "omit",
      referrerPolicy: "no-referrer",
    });
    if (!resposta.ok) throw new Error(`${url}: ${resposta.status}`);
    return comoTexto ? await resposta.text() : new Uint8Array(await resposta.arrayBuffer());
  } catch (falha) {
    throw { NaoRespondeu: String(falha?.message ?? falha) };
  }
}

/** Um arquivo do catálogo e a assinatura dele: um sem o outro não serve. */
async function buscarAssinado(endereco, nome) {
  const url = `${endereco}/${nome}`;
  const bytes = await buscarNoCatalogo(url, false);
  return { bytes, assinatura: await buscarNoCatalogo(`${url}.minisig`, true) };
}

/**
 * **O `instalar_do_catalogo` do desktop**, na mesma ordem: o catálogo
 * conferido, as revogações conferidas, o plano, os bytes baixados, **o
 * conjunto conferido**, e só então o armazém. Rejeita com a `FalhaNoCatalogo`
 * do desktop; resolve com o hash do que ficou guardado.
 */
async function instalarDoCatalogoNaPagina(id, versao) {
  const mods = await osModsDaPagina();
  const endereco = mods.endereco();
  const catalogo = await buscarAssinado(endereco, "catalogo.json");
  const lido = mods.lerOCatalogo(catalogo);
  if (lido.falha) throw lido.falha;
  // As revogações que não respondem **não** viram lista vazia: seguir sem
  // elas é instalar sem saber se aquela versão foi retirada.
  const revogacoes = await buscarAssinado(endereco, "revogacoes.json");
  const plano = mods.planejar(catalogo, revogacoes, { id, versao });
  if (plano.falha) throw plano.falha;
  const arquivos = [];
  for (const [caminho, url] of plano.ok.arquivos) arquivos.push([caminho, await buscarNoCatalogo(url, false)]);
  const conferido = mods.conferir(arquivos, plano.ok.hash);
  if (conferido.falha) throw conferido.falha;
  try {
    await guardarOPacote({ hash: conferido.ok.hash, id: conferido.ok.id, versao, arquivos });
  } catch (falha) {
    // A falha é desta página, e não do catálogo nem da rede.
    throw { NaoInstalou: { NaoCopiei: String(falha?.message ?? falha) } };
  }
  return conferido.ok.hash;
}

// ------------------------------------------------------------------- os corpos

/**
 * O corpo de cada atendido que já tem um. `bancada/ponte-web.cjs` confere que
 * todo atendido tem corpo aqui ou está em `AINDA_A_FAZER`, e nunca os dois.
 */
let estadoPessoalDaPonte = { estado: "Subindo" };
function nomeNaAgendaPessoalWeb(nome) {
  const texto = String(nome || "").trim();
  if (new TextEncoder().encode(texto).length > 128 || /[\u0000-\u001f\u007f]/.test(texto)) throw "NomeInvalido";
  return texto || null;
}
function pessoalWebNaPonte() {
  if (!window.seelePessoalWeb) throw new Error("Conversa pessoal ainda está preparando");
  return window.seelePessoalWeb;
}

// ------------------------------------------------ a notificação do navegador
//
// O que `notificar_no_sistema` é no app (`src/notificacao.rs`), aqui é a API
// `Notification` do navegador. A regra — o que notifica, a repetição, o texto —
// é da casca (`notificacao-do-sistema.js`), a mesma do app; a ponte guarda a
// escolha na origem, lê a permissão e confere o que o Rust confere do lado
// dele: a preferência, a página na frente e o texto com teto.
//
// **Onde não há, a ponte diz que não há** (`NaoHa`), em vez de fingir uma
// opção: o Safari do iPhone e do iPad não tem `Notification` fora de página
// instalada, e o Chrome do Android tem o nome e recusa o construtor (lá a
// notificação é só a de um service worker, que esta página não tem). O
// segundo caso só se descobre tentando, e a tentativa é a confirmação que sai
// no gesto de ligar.

/** A API do navegador, ou `null` onde ela não existe. */
function notificacaoDoNavegador() {
  const api = globalThis.Notification;
  return typeof api === "function" ? api : null;
}

/** O construtor já recusou nesta página (o Chrome do Android): não há. */
let notificacaoSemConstrutor = false;

/** A permissão, pelos nomes que a casca lê (`FRASES_DA_NOTIFICACAO.estado`). */
function permissaoDeNotificar() {
  const api = notificacaoDoNavegador();
  if (!api || notificacaoSemConstrutor) return "NaoHa";
  if (api.permission === "granted") return "Concedida";
  return api.permission === "denied" ? "Negada" : "PorPedir";
}

/** O que a casca desenha em CONFIGURAÇÕES: a escolha guardada e a permissão de agora. */
function retratoDasNotificacoes() {
  const permissao = permissaoDeNotificar();
  return {
    ligadas: permissao !== "NaoHa" && guardadoNaOrigem(CHAVES_DA_ORIGEM.notificacoes) === "sim",
    permissao,
  };
}

/** Os tetos de `notificacao.rs` (`TETO_DO_TITULO`, `TETO_DO_CORPO`), em caracteres. */
const TETOS_DA_NOTIFICACAO = Object.freeze({ titulo: 80, corpo: 200 });

/** Uma linha, sem caractere de controle, com teto: o `limpar` do Rust. */
function limparTextoDaNotificacao(texto, teto) {
  const limpo = Array.from(String(texto ?? "").replace(/[\p{Cc}\s]+/gu, " ").trim());
  return limpo.length <= teto ? limpo.join("") : `${limpo.slice(0, teto - 1).join("")}…`;
}

/** A página está à vista e com o foco: o aviso de dentro basta. */
function paginaNaFrente() {
  try {
    if (document.visibilityState === "hidden") return false;
    return typeof document.hasFocus === "function" ? document.hasFocus() : false;
  } catch {
    return false;
  }
}

/**
 * Mostra uma notificação. Lança se o navegador recusar o construtor.
 *
 * O clique traz a página à frente e devolve o `lugar` à casca
 * (`seele://notificacao-clicada`), que decide para onde ir. A `marca` é a
 * `tag` do navegador: duas com a mesma marca são uma, a segunda no lugar da
 * primeira.
 */
function mostrarNotificacaoDoNavegador(titulo, corpo, { marca, lugar = null } = {}) {
  const api = notificacaoDoNavegador();
  const notificacao = new api(titulo, { body: corpo, tag: marca, icon: "icone-192.png" });
  notificacao.onclick = () => {
    try {
      globalThis.focus?.();
    } catch {
      /* O navegador decide se a página vem à frente. */
    }
    notificacao.close?.();
    emitirNaPonte("seele://notificacao-clicada", lugar);
  };
  return notificacao;
}

const ATENDIMENTOS_DA_PONTE = Object.freeze({
  // Chamado sem gesto (CONFIGURAÇÕES aberta, e a cada acontecimento que pode
  // notificar): só lê.
  estado_das_notificacoes: () => retratoDasNotificacoes(),
  // **Dentro do gesto**: o `requestPermission` é a primeira coisa que espera, e
  // nada espera antes dele. O navegador pergunta uma vez; uma recusa antiga
  // volta na hora, sem pergunta, e a escolha fica guardada mesmo assim — a
  // tela diz «o navegador não deixa» e o caminho para mudar, e liberar depois
  // não pede outro gesto.
  ligar_notificacoes: async ({ ligadas, confirmacao } = {}) => {
    const api = notificacaoDoNavegador();
    if (!ligadas || !api || notificacaoSemConstrutor) {
      if (!gravarNaOrigem(CHAVES_DA_ORIGEM.notificacoes, "nao")) return Promise.reject("NaoGravei");
      return retratoDasNotificacoes();
    }
    if (api.permission === "default") {
      try {
        await api.requestPermission();
      } catch (falha) {
        console.warn("ponte: o navegador não perguntou pela notificação:", falha);
      }
    }
    if (!gravarNaOrigem(CHAVES_DA_ORIGEM.notificacoes, "sim")) return Promise.reject("NaoGravei");
    // A confirmação: é ela que prova que este navegador notifica. Onde o
    // construtor é recusado, a opção volta a desligada e a tela diz que não há.
    if (api.permission === "granted" && confirmacao?.titulo) {
      try {
        mostrarNotificacaoDoNavegador(
          limparTextoDaNotificacao(confirmacao.titulo, TETOS_DA_NOTIFICACAO.titulo),
          limparTextoDaNotificacao(confirmacao.corpo, TETOS_DA_NOTIFICACAO.corpo),
          { marca: "seele:ligadas" },
        );
      } catch (falha) {
        console.warn("ponte: este navegador recusa a notificação da página:", falha);
        notificacaoSemConstrutor = true;
        gravarNaOrigem(CHAVES_DA_ORIGEM.notificacoes, "nao");
      }
    }
    return retratoDasNotificacoes();
  },
  // As recusas levam os nomes das do Rust (`RecusaDeNotificar`), e mais uma que
  // só a página sabe dar: `SemPermissao`.
  notificar_no_sistema: ({ motivo, titulo, corpo, lugar } = {}) => {
    const retrato = retratoDasNotificacoes();
    if (!retrato.ligadas) return Promise.reject("Desligadas");
    if (retrato.permissao !== "Concedida") return Promise.reject("SemPermissao");
    if (paginaNaFrente()) return Promise.reject("JanelaNaFrente");
    const limpo = limparTextoDaNotificacao(titulo, TETOS_DA_NOTIFICACAO.titulo);
    if (!limpo) return Promise.reject("SemTexto");
    try {
      mostrarNotificacaoDoNavegador(limpo, limparTextoDaNotificacao(corpo, TETOS_DA_NOTIFICACAO.corpo), {
        marca: `seele:${motivo}:${lugar?.sessao ?? ""}`,
        lugar: lugar ?? null,
      });
    } catch (falha) {
      console.warn("ponte: a notificação não saiu:", falha);
      notificacaoSemConstrutor = true;
      return Promise.reject("NaoSaiu");
    }
    return null;
  },
  meu_codigo: () => meuCodigoPessoalWeb(),
  amigos: () => contatosPessoaisWeb(true),
  imagens_do_amigo: ({ codigo } = {}) => imagensDoAmigoWeb(codigo),
  contatos_da_agenda: () => contatosPessoaisWeb(),
  adicionar_amigo: ({ codigo, nome } = {}) => {
    const dado = nomeNaAgendaPessoalWeb(nome);
    return alterarContatoPessoalWeb(codigo, c => ({ ...c, amigo: true, nome: dado || c.nome })).then(() => {});
  },
  tirar_dos_amigos: ({ codigo } = {}) => alterarContatoPessoalWeb(codigo, c => ({ ...c, amigo: false })).then(() => {}),
  dar_nome_na_agenda: ({ codigo, nome } = {}) => {
    const dado = nomeNaAgendaPessoalWeb(nome);
    return alterarContatoPessoalWeb(codigo, c => ({ ...c, nome: dado })).then(() => {});
  },
  bloquear: ({ codigo, bloqueado } = {}) => alterarContatoPessoalWeb(codigo, c => ({ ...c, bloqueado: Boolean(bloqueado) })).then(() => {}),
  estado_da_sala: () => structuredClone(estadoPessoalDaPonte),
  receber_ligacoes: ({ receber } = {}) => pessoalWebNaPonte().receber(receber),
  atender: () => pessoalWebNaPonte().atender(),
  recusar: () => pessoalWebNaPonte().recusar(),
  encerrar_a_ligacao: () => pessoalWebNaPonte().encerrar(),
  // **Nunca `entrar`.** Se viesse, `cumprirAAbertura` (`tela-boot.js`)
  // conectaria sem toque, contra o ADR 0057: o link do navegador entra pela
  // tela ENTRAR EM (3.4). E nunca `hospedar`.
  abertura: () => ({ hospedar: false, nome_publico: null, entrar: null, pelo_lancador: false }),
  plataforma: () => "web",
  avisos_dos_dados_locais: () => [],
  // Quem recusa uma versão revogada é a origem, que não serve a página.
  conferir_esta_versao: () => null,
  atualizacao_que_nao_pegou: () => null,
  ha_ajustes_de_acessibilidade: () => false,
  // Salvar um anexo é o download do navegador.
  pasta_de_downloads: () => "",
  versoes_instaladas: () => [],
  estado_da_primeira_abertura: () => null,
  // **Opaca**, como no desktop: um `KeyboardEvent.code`, que quem lê o teclado
  // (a casca) nomeia. No celular não há tecla: falar apertando é o SEGURAR
  // PARA FALAR da faixa de voz.
  tecla_de_falar: () => (CASCA_DA_PONTE === "larga" ? guardadoNaOrigem(CHAVES_DA_ORIGEM.tecla) : null),
  // **O tema da moldura** (2.0.7, a moldura na página larga): no app ele vai à
  // barra de título e a um arquivo; aqui, só à origem. Sem escolha, só
  // consulta, e o padrão é o do app: escuro. Chamado sem gesto, ao carregar.
  tema_da_janela: ({ tema } = {}) => {
    if (tema == null) {
      const guardado = guardadoNaOrigem(CHAVES_DA_ORIGEM.tema);
      return TEMAS_DA_JANELA.includes(guardado) ? guardado : "escuro";
    }
    if (!TEMAS_DA_JANELA.includes(tema)) return Promise.reject("tema desconhecido");
    return gravarNaOrigem(CHAVES_DA_ORIGEM.tema, tema) ? tema : Promise.reject("gravar");
  },
  // Chamado sem gesto (ao carregar, e a cada meio segundo com CONFIGURAÇÕES
  // aberta): uma recusa seria um aviso no console de toda página. `null` é «o
  // navegador não tem atalho para o computador inteiro», e a opção não aparece.
  estado_da_tecla_global: () => null,
  limite_da_mensagem: () => structuredClone(CONSTANTES_DO_DESKTOP.limite_da_mensagem),
  limites_dos_campos: () => structuredClone(CONSTANTES_DO_DESKTOP.limites_dos_campos),
  regras_de_previa: () => structuredClone(CONSTANTES_DO_DESKTOP.regras_de_previa),
  regras_do_icone_do_server: () => structuredClone(CONSTANTES_DO_DESKTOP.regras_do_icone_do_server),
  apis_de_mod_aceitas: () => structuredClone(CONSTANTES_DO_DESKTOP.apis_de_mod_aceitas),
  dominios_de_gif: () => structuredClone(CONSTANTES_DO_DESKTOP.dominios_de_gif),
  controles_da_voz: controlesDaVozGuardados,
  // Sem sessão, o mapa vazio, como o `unwrap_or_default` do desktop.
  volumes_locais: () => (sessaoDaPonte.atual ? Promise.resolve(pelaSessao("volumes_locais")({})).catch(() => ({})) : {}),
  snapshot: () => comASessao((sessao) => sessao.snapshot()),
  disconnect: () => sairDaSessaoDaPonte(),
  // **As várias sessões da página** (E3; fronteiras §6), o mesmo vocabulário
  // do app.
  sessoes: () => sessoesNaPonte(),
  ver_sessao: ({ sessao, epoca } = {}) => {
    const aberta = sessoesDaPonte.get(sessao);
    if (!aberta) return Promise.reject("NotConnected");
    // **A época da troca** (base.js): um pedido mais velho que o último
    // aplicado não muda a vista daqui, nem que chegue depois.
    if (typeof epoca === "number") {
      if (epoca < epocaAplicadaNaPonte) return Promise.reject({ VistaSuperada: { sessao, epoca } });
      epocaAplicadaNaPonte = epoca;
    }
    vistaDaPonte = sessao;
    aberta.naoLidas = 0;
    aberta.mudou = false;
    // A época da vista sobe: os MODs da anterior param, como numa saída.
    geracaoDaPonte += 1;
    aberta.geracao = geracaoDaPonte;
    avisarAsSessoes(sessao, "vista");
    return {
      carimbo: carimboDaPonte(aberta), vista: geracaoDaPonte, geracao: geracaoDaPonte,
      snapshot: aberta.acabou ? null : retratoDaSessao(aberta), veredito: "Known",
    };
  },
  encerrar_sessao: ({ carimbo } = {}) => {
    const aberta = sessoesDaPonte.get(carimbo?.sessao);
    if (!aberta) return null;
    sessaoDoPedido = aberta;
    try {
      return sairDaSessaoDaPonte();
    } finally {
      sessaoDoPedido = null;
    }
  },
  focar_voz: ({ carimbo } = {}) => focarAVozNaPonte(carimbo?.sessao ?? 0),
  // **A sessão pelo navegador** (2.6): o `connect` pela WebTransport, e os
  // comandos da sessão pelo `.wasm`, que faz o que a FFI faz em cada um.
  connect: abrirASessaoPelaPonte,
  soltar_a_entrada: ({ geracao } = {}) => {
    const sessao = [...sessoesDaPonte.values()].find((s) => s.geracao === geracao);
    if (!sessao || sessao.acabou || geracao == null || sessao.geracao !== geracao) return false;
    sessao.abortar?.();
    return sairDaSessaoDaPonte(sessao).then(() => true);
  },
  // **A entrada pela casca larga** (D-web-3): o SERVIDORES e o link colado.
  // Quem lê é a função do desktop, dentro do `.wasm` (`entrada_ler`): um
  // `seele://` é convite, e o `analisar_convite` diz que não é link do
  // navegador. Daqui só o que a página sabe e o desktop não: o seu código, o
  // nome da agenda, o `@CÓDIGO` escrito com a arroba, e o link da página, que
  // para a função do desktop é endereço e aqui é convite. O resto é endereço,
  // que o `connect` só aceita de um servidor deste aparelho.
  ler_entrada: async ({ texto } = {}) => {
    const escrito = String(texto ?? "").trim();
    let lida = await lerAEntrada(escrito);
    if (lida.Endereco !== undefined && escrito.startsWith("@")) {
      const semArroba = await lerAEntrada(escrito.slice(1));
      if (semArroba === "CodigoComErro" || semArroba.Codigo !== undefined) lida = semArroba;
    }
    if (lida === "CodigoComErro") return "CodigoComErro";
    // **O código de um servidor** (ADR 0069): o link curto ou o código solto,
    // no formato do comando do desktop (`ligar::EntradaColada`), para a tela
    // ter um caminho só. O `.wasm` diz `convite` e não o alvo; o alvo é o
    // `#CÓDIGO` do desktop (`seele_ffi::alvo_do_codigo_do_servidor`).
    if (lida.CodigoDoServidor !== undefined) return entradaDoCodigoDoServidor(lida.CodigoDoServidor);
    if (lida.CodigoDoServidorComErro !== undefined) return { CodigoDoServidorComErro: lida.CodigoDoServidorComErro };
    // **O nome de um servidor** (`seele://serginho`, emenda de 03/12/2026 ao
    // ADR 0069), no formato do desktop: a tela pede o `resolver_nome`, logo
    // abaixo, antes de seguir como num código.
    if (lida.NomeDoServidor !== undefined) {
      const { nome, convite, sala, versao } = lida.NomeDoServidor;
      return { NomeDoServidor: { nome, token: convite ?? null, sala: sala ?? null, versao: versao ?? null } };
    }
    if (lida.Codigo !== undefined) {
      const codigo = lida.Codigo;
      if (codigo === await meuCodigoPessoalWeb()) return "SeuCodigo";
      const contato = (await contatosPessoaisWeb()).find(c => c.codigo === codigo);
      return { Codigo: { codigo, alvo: `@${codigo}`, nome: contato?.nome || null } };
    }
    if (lida.Convite !== undefined) return { Convite: escrito };
    const lido = await lerOLink(escrito);
    // Um endereço cru é `OutraOrigem` para o `analisar_link`, e segue como
    // endereço. Um link com esquema (`https://` de outra página) segue como
    // link, e o `analisar_convite` diz que ele não abre aqui: como endereço,
    // ele caía na frase de quem digitou só o endereço.
    return lido.erro === "OutraOrigem" && !escrito.includes("://") ? { Endereco: escrito } : { Convite: escrito };
  },
  // **Abre `seele://nome`** como o desktop (`resolver_nome`): a busca no
  // serviço de contas desta página e a conferência da assinatura pelo `.wasm`.
  resolver_nome: ({ link } = {}) => resolverONomeNaPagina(String(link ?? "").trim()),
  analisar_convite: async ({ link } = {}) => {
    const texto = String(link ?? "").trim();
    const lido = await lerOLink(texto);
    if (lido.erro) {
      // O erro chega como nome (`"OutraOrigem"`) ou como objeto com campo
      // (`{ OutraLinha: { versao } }`): a frase é a do nome, nos dois.
      const nome = typeof lido.erro === "object" && lido.erro ? Object.keys(lido.erro)[0] : lido.erro;
      const detalhe = lido.detalhe ?? lido.erro?.Convite;
      const aposentado = detalhe === "DominioDescontinuado" || nome === "DominioDescontinuado";
      // **O link curto, ou o código do servidor solto** (ADR 0069), que o
      // `analisar_link` não abre (ele não traz endereço nem impressão): fica
      // guardado como o link colado, e o `connect` o entrega à identidade pelo
      // `#CÓDIGO`. A origem aposentada tem a frase de sempre.
      const doCodigo = aposentado ? null : await analisarOCodigoDoServidor(texto);
      if (doCodigo) return doCodigo;
      const frase = FRASES_DO_LINK[aposentado && detalhe === "DominioDescontinuado" ? detalhe : nome] ?? FRASES_DO_LINK.Convite;
      return Promise.reject({ RecusaDaPonte: { comando: "analisar_convite", frase } });
    }
    linkColadoDaPonte = { texto, alvo: lido.link.alvo, impressao: lido.link.impressao };
    // A página fala só a linha dela: o link do navegador entra aqui mesmo.
    return { alvo: lido.link.alvo, token: lido.link.convite ?? null, versao: lido.link.versao ?? null, para_entrar: "Aqui" };
  },
  cancelar_ligacao: () => {
    const cancelar = entradaEmCurso.cancelar;
    if (!cancelar) return false;
    cancelar();
    return true;
  },
  // Os SERVIDORES DESTE APARELHO da identidade, na forma do `Conhecido` do
  // desktop. Sem identidade, a lista vazia, como o desktop sem o arquivo.
  // **E os da conta aberta na página** (relato do dono de 05/12: entrar na
  // conta traz os servidores para a tela inicial, no app e no navegador): os
  // que a página ainda não conhece (pelo endereço ou pela impressão), sem
  // «Remover» e entrando pela porta da aba CONTA (`chaveDaConta`, a chave
  // natural do item: o convite fica na conta da página e não vem ao cartão).
  conhecidos: async () => {
    let daqui = [];
    try {
      const identidade = await identidadeDaPagina();
      daqui = (await identidade.conhecidos()).map((servidor) => ({
        alvo: servidor.endereco,
        apelido: servidor.apelido ?? "",
        voice_room: null,
        visto_em: servidor.visto ? Math.floor(servidor.visto / 1000) : 0,
        nome: servidor.nome ?? null,
        ...(servidor.icone ? { icone: servidor.icone } : {}),
        caminhos: [],
        bilhete: null,
        impressao: servidor.impressao,
        caminho_bps: null,
      }));
    } catch (falha) {
      console.warn("ponte: os servidores deste aparelho não abriram:", falha);
      daqui = [];
    }
    const daConta = typeof servidoresDaContaNaPagina === "function" ? servidoresDaContaNaPagina() : [];
    const enderecos = new Set(daqui.map((c) => c.alvo));
    const impressoes = new Set(daqui.map((c) => c.impressao).filter(Boolean));
    for (const servidor of daConta) {
      if (enderecos.has(servidor.endereco) || impressoes.has(servidor.chave)) continue;
      enderecos.add(servidor.endereco);
      const codigo = servidor.endereco.startsWith("#") ? servidor.endereco.slice(1) : null;
      daqui.push({
        alvo: servidor.endereco,
        apelido: "",
        voice_room: null,
        visto_em: 0,
        nome: servidor.nome || null,
        caminhos: [],
        bilhete: null,
        impressao: null,
        caminho_bps: null,
        ...(codigo ? { codigo } : {}),
        daConta: true,
        chaveDaConta: servidor.chave,
      });
    }
    return daqui;
  },
  servidores_na_vps_da_conta: async () => {
    if (typeof contaDaPagina !== "function") return [];
    try {
      return await contaDaPagina().servidoresNaVps();
    } catch (falha) {
      return Promise.reject(falha === "sem-rede" ? "sem_rede" : "servico");
    }
  },
  esquecer: async ({ alvo } = {}) => {
    const identidade = await identidadeDaPagina();
    for (const servidor of await identidade.conhecidos()) {
      if (servidor.endereco === alvo) await identidade.esquecerOServidor(servidor.impressao);
    }
    return null;
  },
  // Os aceites de MODs são guardados pela impressão do servidor (a chave da
  // identidade); a casca do desktop pergunta pelo endereço.
  aceite_de_mods: async ({ alvo } = {}) => {
    const impressao = await impressaoDoEndereco(alvo);
    return impressao ? aceiteDeModsGuardado(impressao) : null;
  },
  aceitar_mods: async ({ alvo, conjunto } = {}) => {
    const impressao = await impressaoDoEndereco(alvo);
    if (!impressao) return Promise.reject({ Recusado: { motivo: "EnderecoInvalido" } });
    return guardarOAceiteDeMods(impressao, String(conjunto ?? "")) ? null : Promise.reject({ Recusado: { motivo: "NaoDeuParaGravar" } });
  },
  esquecer_aceite_de_mods: async ({ alvo } = {}) => {
    const impressao = await impressaoDoEndereco(alvo);
    if (!impressao) return Promise.reject({ Recusado: { motivo: "EnderecoInvalido" } });
    return guardarOAceiteDeMods(impressao, null) ? null : Promise.reject({ Recusado: { motivo: "NaoDeuParaGravar" } });
  },
  aceites_de_mods: async () => {
    let servidores = [];
    try {
      servidores = await (await identidadeDaPagina()).conhecidos();
    } catch {
      servidores = [];
    }
    return aceitesDeModsGuardados().map((aceite) => ({
      alvo: servidores.find((servidor) => servidor.impressao === aceite.impressao)?.endereco ?? aceite.impressao,
      conjunto: aceite.conjunto,
      quando: aceite.quando,
    }));
  },
  // O nome e o ícone do servidor, anotados com ele neste aparelho; calado em
  // toda falha, como no desktop.
  lembrar_aparencia_do_servidor: async () => {
    const sessao = sessaoDaPonte.atual;
    if (!sessao || sessao.acabou) return null;
    try {
      const nome = sessao.snapshot().server;
      const icone = sessao.atender("icone_do_server", {})?.resposta ?? null;
      await (await identidadeDaPagina()).lembrarAAparencia(sessao.alvo.impressao, { nome, icone });
    } catch (falha) {
      console.warn("ponte: a aparência do servidor não ficou guardada:", falha);
    }
    return null;
  },
  // **A prévia de um link** (ADR 0053), com as regras do desktop: o endereço
  // que pode sair, o destino que não é reservado, o consentimento do domínio, o
  // juiz das imagens, e a mídia que uma página de GIF declara.
  previa_de_link: async ({ url } = {}) => {
    const { alvo, recusa } = enderecoQuePodeSair(String(url ?? ""));
    if (recusa) return Promise.reject({ NaoEAberto: recusa });
    let host;
    try {
      host = new URL(alvo).hostname;
    } catch (falha) {
      return Promise.reject({ NaoEAberto: String(falha && falha.message ? falha.message : falha) });
    }
    if (!(await pelaPagina("destino_de_previa")({ host }))) return Promise.reject({ DestinoPrivado: minusculasAscii(host) });
    const dominio = minusculasAscii(host);
    if (!previaConsentida(previasConsentidas(), dominio)) return Promise.reject({ SemConsentimento: { dominio } });
    const primeira = await buscarComTeto(alvo);
    const imagem = await desenhavel(primeira);
    if (imagem) return imagem;
    if (eDeUmDominioDeGif(alvo) && primeira.alegado.startsWith("text/html")) {
      const midia = await pelaPagina("midia_da_pagina")({ html: new TextDecoder().decode(primeira.bytes) });
      if (!midia || !eDeUmDominioDeGif(midia)) return Promise.reject("NaoEImagem");
      const daMidia = await desenhavel(await buscarComTeto(midia));
      return daMidia ?? Promise.reject("NaoEImagem");
    }
    return Promise.reject("NaoEImagem");
  },
  // **Os anexos**: pedidos ao servidor e lidos pelo `.wasm` (o hash
  // conferido lá), julgados pelo mesmo juiz do desktop na prévia, e salvos pelo
  // download do navegador com o nome conferido pelas regras do desktop.
  prever_anexo: ({ anexo } = {}) =>
    comASessao(async (sessao) => {
      const lido = await receberUmAnexo(sessao, anexo, { teto: CONSTANTES_DO_DESKTOP.regras_de_previa.limit });
      const chegada = lido.bytes ? "bytes" : lido.grande ? "grande_demais" : "nao_veio";
      return sessao.previa({ attachment: anexo, claimed: lido.descricao?.tipo ?? "", chegada }, lido.bytes);
    }),
  destino_do_anexo: async ({ anexo } = {}) => {
    const sessao = sessaoDaPonte.atual;
    if (!sessao) return Promise.reject({ reason: "AnexoDesconhecido", claimed: "", folder: PASTA_DO_NAVEGADOR });
    return pelaSessao("destino_do_anexo")({ anexo, pasta: PASTA_DO_NAVEGADOR });
  },
  // Responde já, como o desktop; o andamento e o fim vêm como
  // `TransferChanged`, e o arquivo vai ao download do navegador.
  salvar_anexo: ({ anexo } = {}) =>
    comASessao(async (sessao) => {
      const destino = sessao.atender("destino_do_anexo", { anexo, pasta: PASTA_DO_NAVEGADOR });
      if (!destino || "erro" in destino) {
        transferencia({ kind: "NotSaved", attachment: anexo, reason: destino?.erro?.reason ?? "Falhou" });
        return null;
      }
      const { file_name: nome } = destino.resposta;
      receberUmAnexo(sessao, anexo, {
        aoAndar: (feito, total) => transferencia({ kind: "Receiving", attachment: anexo, done: feito, total }),
      }).then(
        (lido) => {
          if (!lido.bytes) return transferencia({ kind: "NotSaved", attachment: anexo, reason: "Falhou" });
          baixar(lido.bytes, nome);
          transferencia({ kind: "Saved", attachment: anexo, path: nome });
        },
        () => transferencia({ kind: "NotSaved", attachment: anexo, reason: "Falhou" }),
      );
      return null;
    }),
  // O número volta quando o cabeçalho está pronto (o hash pede os bytes); a
  // subida segue depois, como no desktop. O arquivo que não está mais aqui cai
  // com o número, como o caminho que sumiu do desktop.
  enviar_anexo: ({ channel, body, caminho, nome, tipo } = {}) =>
    comASessao(async (sessao) => {
      const guardado = ALCAS_DA_PONTE.get(String(caminho ?? ""));
      const claro = guardado ? new Uint8Array(await guardado.arquivo.arrayBuffer()) : new Uint8Array(0);
      // **Num servidor cego** (ADR 0076) sobem os bytes cifrados (o hash e o
      // tamanho são os deles), e o nome, o tipo e o tamanho reais vão no corpo
      // cifrado; o `.wasm` põe o nome e o tipo neutros no cabeçalho.
      const cego = guardado && sessao.cego?.ativo() ? sessao.cego : null;
      const bytes = cego ? cego.anexoCifrado(claro) : claro;
      const legenda = String(body ?? "");
      const corpo = cego
        ? cego.cifrar(channel, legenda.trim(), { nome: String(nome ?? ""), tipo: String(tipo ?? ""), tamanho: claro.length })
        : legenda;
      const hash = guardado ? await hashDoArquivo(bytes) : "0".repeat(64);
      const feito = await pelaSessao("cabecalho_do_anexo")({
        channel,
        body: corpo,
        nome: String(nome ?? ""),
        tipo: String(tipo ?? ""),
        tamanho: bytes.length,
        hash,
      });
      if (feito.recusa) {
        console.warn(`ponte: o anexo ${feito.id} não sobe: ${feito.recusa}`);
        setTimeout(() => transferencia({ kind: "Fell", client_message_id: feito.id }), 0);
        return feito.id;
      }
      setTimeout(() => subirOAnexo(sessao, feito.id, feito.cabecalho, bytes), 0);
      return feito.id;
    }),
  // **As imagens**: o seletor dentro do gesto, a escada do desktop, e o fio
  // pelo `.wasm` (que confere o PNG como o `check_server_icon`).
  // Guardada nesta origem, e subida agora se há sessão; sem sessão, sobe na
  // próxima entrada, como no desktop.
  escolher_minha_imagem: () =>
    escolherUmaImagem().then(async (arquivo) => {
      if (!arquivo) return false;
      const png = await encolherAImagem(arquivo);
      if (!png || !gravarNaOrigem(CHAVES_DA_ORIGEM.retrato, dataUriDoPng(png))) return Promise.reject("IconNotAPicture");
      if (sessaoDaPonte.atual) await pelaSessao("minha_imagem")({ icone: Array.from(png) });
      return true;
    }),
  tirar_minha_imagem: async () => {
    if (!gravarNaOrigem(CHAVES_DA_ORIGEM.retrato, null)) return Promise.reject("IconNotAPicture");
    if (sessaoDaPonte.atual) await pelaSessao("minha_imagem")({ icone: null });
    return null;
  },
  estado_da_sessao: () => ({
    geracao: sessaoDaPonte.atual?.geracao ?? 0,
    eventos_descartados: 0,
    comandos_recusados: sessaoDaPonte.atual?.contas.naoSairam ?? 0,
    falas_descartadas: 0,
    mods_nativos: [],
  }),
  messages: pelaSessao("messages"),
  open_channel: pelaSessao("open_channel"),
  send_message: pelaSessaoComCifra("send_message"),
  reenviar_mensagem: pelaSessaoComCifra("reenviar_mensagem"),
  descartar_mensagem: pelaSessao("descartar_mensagem"),
  remover_mensagem: pelaSessao("remover_mensagem"),
  // A mesa de texto da 1.0: a edição nas duas cascas, e a lista de banidos
  // com o desbanir na larga (`SO_NA_CASCA_LARGA`). Responder é o
  // `send_message` de cima, com `repliesTo`.
  editar_mensagem: pelaSessaoComCifra("editar_mensagem"),
  // **O servidor cego** (ADR 0076), como no app: o convite com a chave (o
  // token chega no evento `ConviteCegoCriado`, com o segredo para o link) e o
  // aviso ao dono.
  criar_convite_cego: ({ observacao = "", entraDireto = false } = {}) =>
    comASessao(async (sessao) => {
      if (!sessao.cego?.ativo()) return Promise.reject("NotConnected");
      sessao.cego.criarConvite(observacao, entraDireto);
      return null;
    }),
  link_do_convite_cego: ({ token, segredo = null } = {}) =>
    comASessao((sessao) => pelaSessaoDe(sessao, "cego_link_do_convite")({
      endereco: sessao.alvo?.endereco, impressao: sessao.alvo?.impressao, token, segredo,
    })),
  // A forma do navegador do mesmo convite, pela mesma escrita do app.
  link_do_navegador_do_convite_cego: ({ link } = {}) =>
    comASessao((sessao) => pelaSessaoDe(sessao, "cego_link_do_navegador")({ link })),
  dispensar_aviso_cego: pelaSessao("cego_dispensar_aviso"),
  desbanir_pessoa: pelaSessao("desbanir_pessoa"),
  listar_banidos: pelaSessao("listar_banidos"),
  banidos: pelaSessao("banidos"),
  dispensar_aviso: pelaSessao("dispensar_aviso"),
  escolher_apelido: pelaSessao("escolher_apelido"),
  membros_fora_do_ar: pelaSessao("membros_fora_do_ar"),
  icone_do_server: pelaSessao("icone_do_server"),
  // Sem sessão, `null`: o desktop não erra aqui.
  imagem_da_pessoa: (args) => (sessaoDaPonte.atual ? pelaSessao("imagem_da_pessoa")(args).catch(() => null) : null),
  // **O perfil público** (0.19): os mesmos comandos, nomes, argumentos e
  // respostas do desktop (`main.rs`), e os mesmos erros (`ErroDoPerfil`).
  perfis: pelaSessao("perfis"),
  selos: pelaSessao("selos"),
  publicar_selo: () => null,
  meu_selo: () => ({ tipo: null, nome: "", mostrar: true }),
  efeitos_dos_outros: () => efeitosDosOutrosNaOrigem(),
  escolher_efeitos_dos_outros: ({ efeitos } = {}) => {
    const limpo = {
      brilho: valorDeEfeito(efeitos?.brilho),
      carimbo: valorDeEfeito(efeitos?.carimbo),
      moldura: valorDeEfeito(efeitos?.moldura),
      selo: valorDeEfeito(efeitos?.selo),
      banner: valorDeEfeito(efeitos?.banner),
    };
    if (!gravarNaOrigem(CHAVES_DA_ORIGEM.efeitos, JSON.stringify(limpo))) throw "disco";
    return null;
  },
  gravar_perfil: pelaSessao("gravar_perfil"),
  tirar_imagem_do_perfil: pelaSessao("tirar_imagem_do_perfil"),
  escolher_imagem_para_recortar: () => escolherAImagemParaRecortar(),
  esquecer_imagem_a_recortar: ({ alca } = {}) => {
    tirarAImagemARecortar(alca);
    return null;
  },
  enviar_imagem_do_perfil: ({ lado, alca, recorte } = {}) => enviarAImagemDoPerfil(lado, alca, recorte),
  // **A imagem do servidor pelo recorte** (2.0.2): o mesmo passo da foto, com
  // a moldura quadrada, e o ícone que cabe (`aplicarAImagemRecortadaDoServidor`).
  escolher_imagem_do_server_para_recortar: () => escolherAImagemParaRecortar(),
  aplicar_imagem_recortada_do_server: ({ alca, recorte } = {}) => aplicarAImagemRecortadaDoServidor(alca, recorte),
  imagem_do_perfil: (args) => lerAImagemDoPerfil(args ?? {}),
  // O banner do servidor (protocolo 18), como no desktop.
  fala_o_banner: pelaSessao("fala_o_banner"),
  banner_do_servidor: ({ hash } = {}) => lerOBannerDoServidor(hash),
  icone_animado_do_servidor: ({ hash } = {}) => lerOIconeAnimadoDoServidor(hash),
  // **O perfil padrão** (0.19): os mesmos comandos, argumentos e respostas do
  // desktop (`perfil_padrao.rs`). A sessão é pega antes de qualquer espera:
  // a do pedido só vale na parte síncrona do atendimento.
  perfil_padrao: () => perfilPadraoNaOrigem(),
  gravar_perfil_padrao: ({ entrada } = {}) => gravarOPerfilPadraoNaOrigem(entrada),
  guardar_imagem_do_perfil_padrao: ({ lado, alca, recorte } = {}) => guardarAImagemDoPadrao(lado, alca, recorte),
  tirar_imagem_do_perfil_padrao: async ({ lado } = {}) => {
    const tinha = Boolean((await padraoGuardado()).foto);
    await trocarAImagemDoPadrao(lado, null, null);
    if (lado === "Foto" && tinha && !gravarNaOrigem(CHAVES_DA_ORIGEM.retrato, null)) throw "NaoGravei";
    return null;
  },
  seguimento_do_perfil_padrao: () =>
    comASessao((sessao) => seguimentoNaOrigem(sessao.alvo?.impressao ?? null)),
  guardar_seguimento_do_perfil_padrao: ({ segue, revisaoAplicada, assinatura } = {}) =>
    comASessao(async (sessao) => {
      const servidor = sessao.alvo?.impressao;
      if (!servidor) throw "NaoGravei";
      const registro = { segue: Boolean(segue), revisao_aplicada: Number(revisaoAplicada) || 0, assinatura: assinatura ?? null };
      try {
        await noBancoDoPadrao(["servidores"], "readwrite", (loja) => loja.put(registro, servidor));
      } catch (falha) {
        console.warn("ponte: o registro do perfil padrão não foi gravado nesta origem:", falha);
        throw "NaoGravei";
      }
      return null;
    }),
  enviar_imagem_do_perfil_padrao: ({ lado, hash } = {}) => enviarAImagemDoPadrao(sessaoDaPonte.atual, lado, hash),
  // A geração que a casca guardou do `connect`: zero ou velha é a de uma
  // sessão que acabou (`confere_geracao`).
  // **Os MODs da sessão**: os pacotes no armazém da página, lidos pelas
  // regras do desktop no `.wasm`.
  mods_instalados: async () => {
    let pacotes;
    try {
      pacotes = await pacotesGuardados();
    } catch (falha) {
      // Sem armazém, a lista vazia, e dito: um MOD que some da lista sem
      // motivo é a pergunta que volta dias depois.
      console.warn("ponte: o armazém dos MODs não abriu:", falha);
      pacotes = [];
    }
    return (await osModsDaPagina()).naTela(pacotes);
  },
  // O `conferir_aceite_dos_mods` do desktop: a identidade é calculada aqui, e o
  // sim é o deste servidor, pela impressão dele.
  conferir_aceite_dos_mods: async ({ geracao, mods = [] } = {}) => {
    recusarSeMorta(geracao);
    const conjunto = await identidadeDaListaWeb(mods);
    const impressao = sessaoDaPonte.atual?.alvo?.impressao;
    const aceito = mods.length === 0 || Boolean(impressao && aceiteDeModsGuardado(impressao) === conjunto);
    modsAceitosDaPonte = aceito ? { geracao, mods: new Set(mods.map((m) => `${m.id} ${m.hash}`)) } : null;
    return { aceito, conjunto };
  },
  codigo_do_mod: async ({ geracao, id, hash } = {}) => {
    recusarSeMorta(geracao);
    if (modsAceitosDaPonte?.geracao !== geracao || !modsAceitosDaPonte.mods.has(`${id} ${hash}`)) throw { Recusado: { motivo: "sem-aceite" } };
    const lido = (await osModsDaPagina()).codigo(await pacoteDoArmazem(hash), { id, hash });
    if (lido.falha) throw lido.falha;
    return lido.ok;
  },
  // A mídia declarada do pacote: o som volta sem `data:`, e os bytes dele
  // pelo `som_do_mod`.
  // A imagem chega reduzida ao `uso` que a região nomeia, ou ao teto geral
  // da mídia de MOD, pela mesma conta do desktop.
  midia_do_mod: async ({ geracao, id, hash, caminho, uso } = {}) => {
    recusarSeMorta(geracao);
    const lido = (await osModsDaPagina()).midia(await pacoteDoArmazem(hash), { id, hash, caminho, uso: String(uso ?? "") });
    if (lido.falha) throw lido.falha;
    return lido.ok;
  },
  som_do_mod: async ({ geracao, id, hash, caminho } = {}) => {
    recusarSeMorta(geracao);
    const lido = (await osModsDaPagina()).som(await pacoteDoArmazem(hash), { id, hash, caminho });
    if (lido.falha) throw lido.falha;
    return lido.ok;
  },
  // **O túnel de jogo não existe no navegador**: a porta é um `127.0.0.1` da
  // máquina de quem joga, e uma página não abre porta. Um MOD com o poder
  // `porta` exige `plataformas: ["app"]` e nem sobe aqui; se um pedido chegar
  // mesmo assim, a recusa tem o nome, e não um erro de ponte.
  tunel_entrar: async () => {
    throw { Recusado: { motivo: "so-no-app" } };
  },
  // `SeeleUI.salvar` (API 8 parte 6) é do poder `porta`, que não sobe aqui.
  salvar_do_mod: async () => {
    throw { Recusado: { motivo: "so-no-app" } };
  },
  // Sem túnel não há o que fechar, e fechar nada não é falha.
  tunel_sair_do_mod: async () => null,
  tuneis_abertos: async () => [],
  // **Rodar um servidor de jogo não existe no navegador**: é um programa na
  // máquina de quem aceita, e uma página não roda programa. Nenhum pedido chega
  // aqui (o evento só nasce no aplicativo); se um verbo for chamado, a recusa
  // tem o nome. A lista, essa, é vazia.
  maquina_aceitar: async () => { throw { Recusado: { motivo: "so-no-app" } }; },
  maquina_recusar: async () => { throw { Recusado: { motivo: "so-no-app" } }; },
  maquina_desligar: async () => { throw { Recusado: { motivo: "so-no-app" } }; },
  maquina_revogar: async () => { throw { Recusado: { motivo: "so-no-app" } }; },
  // **O registro das chamadas é do app** (`registro_de_chamada.rs`): a página
  // não grava chamada nenhuma, e o COPIAR DIAGNÓSTICO nem aparece aqui
  // (`tela-server.js`). Se alguém o chamar mesmo assim, a resposta é a verdade:
  // nenhuma chamada gravada neste navegador.
  diagnostico_da_ultima_chamada: async () => null,
  maquinas_aceitas: async () => [],
  maquinas_sobras: async () => [],
  // **O seletor do MOD**: a pessoa escolhe, e o MOD recebe um número e lê os
  // bytes em pedaços. As regras e o guarda moram no `.wasm`; os bytes, aqui.
  escolher_para_o_mod: async ({ geracao, id, finalidade, papeis, extensoes, limiteDeBytes } = {}) => {
    recusarSeMorta(geracao);
    const mods = await osModsDaPagina();
    const regras = mods.regrasDoSeletor({ finalidade, extensoes, limiteDeBytes });
    const arquivo = await abrirOSeletor(regras.extensoes.map((extensao) => `.${extensao}`).join(","));
    if (!arquivo) return null;
    if (arquivo.size > regras.teto) throw { Recusado: { motivo: "arquivo-grande-demais" } };
    let bytes;
    try {
      bytes = new Uint8Array(await arquivo.arrayBuffer());
    } catch {
      throw { Recusado: { motivo: "arquivo-ilegivel" } };
    }
    const guardado = mods.guardarOEscolhido(
      { id, geracao, papeis, tamanho: bytes.length, viva: geracaoViva(geracao) },
      bytes.subarray(0, COMECO_DO_ESCOLHIDO),
    );
    if (guardado.falha) throw guardado.falha;
    BYTES_DOS_ESCOLHIDOS.set(guardado.ok.id, bytes);
    return guardado.ok;
  },
  pedaco_do_escolhido: async ({ geracao, id, arquivo, inicio } = {}) => {
    recusarSeMorta(geracao);
    const mods = await osModsDaPagina();
    const faixa = mods.pedacoDoEscolhido({ geracao, id, arquivo, inicio });
    if (faixa.falha) throw faixa.falha;
    return mods.base64De(BYTES_DOS_ESCOLHIDOS.get(arquivo).subarray(faixa.ok.inicio, faixa.ok.fim));
  },
  // Sem conferir a geração, como o desktop: soltar o que não é de quem pede
  // não faz nada, e não é erro.
  soltar_escolhido: async ({ geracao, id, arquivo } = {}) => {
    if ((await osModsDaPagina()).soltarOEscolhido({ geracao, id, arquivo })?.soltou) BYTES_DOS_ESCOLHIDOS.delete(arquivo);
    return null;
  },
  // O escolhido sobe ao volume do MOD, e é consumido antes, dê o envio certo
  // ou não.
  enviar_imagem_mod: async ({ geracao, id, arquivo, token } = {}) => {
    recusarSeMorta(geracao);
    const mods = await osModsDaPagina();
    const tirado = mods.tirarOEscolhido({ geracao, id, arquivo });
    if (tirado.falha) throw tirado.falha;
    const bytes = BYTES_DOS_ESCOLHIDOS.get(arquivo);
    BYTES_DOS_ESCOLHIDOS.delete(arquivo);
    const sessao = sessaoDaPonte.atual;
    if (!sessao || !bytes) throw { Recusado: { motivo: "sessao-encerrada" } };
    const pedido = sessao.pedidoDeImagemDeMod({ enviar: { id, token, bytes: bytes.length } });
    if (pedido.falha) throw pedido.falha;
    const feito = await transferirAImagem(sessao, mods, pedido.ok, bytes, (alca) =>
      mods.respostaAcabou(alca, { imagem: false, viva: geracaoViva(geracao) }),
    );
    if (feito.falha) throw feito.falha;
    return null;
  },
  // A imagem que o MOD guardou no servidor, lida pelo volume depois de ele
  // autorizar, e pronta pelo caminho comum (reduzida ao uso).
  ler_imagem_mod: async ({ geracao, id, channel, payload, uso } = {}) => {
    recusarSeMorta(geracao);
    const sessao = sessaoDaPonte.atual;
    if (!sessao) throw { Recusado: { motivo: "sessao-encerrada" } };
    const mods = await osModsDaPagina();
    const pedido = sessao.pedidoDeImagemDeMod({ ler: { id, channel, payload: String(payload ?? "") } });
    if (pedido.falha) throw pedido.falha;
    const lida = await transferirAImagem(sessao, mods, pedido.ok, null, (alca) =>
      mods.respostaAcabou(alca, { imagem: true, viva: geracaoViva(geracao), uso: String(uso ?? "") }),
    );
    if (lida.falha) throw lida.falha;
    return lida.ok;
  },
  // A mídia que o MOD recebeu do servidor, reduzida ao uso que a janela nomeia.
  midia_em_bytes: async ({ geracao, base64, uso } = {}) => {
    recusarSeMorta(geracao);
    const lido = (await osModsDaPagina()).midiaDoServidor(String(base64 ?? ""), String(uso ?? ""));
    if (lido.falha) throw lido.falha;
    return lido.ok;
  },
  // `false`: o navegador não hospeda, e não há servidor daqui a reaplicar.
  instalar_mod_do_catalogo: async ({ id, versao } = {}) => {
    await instalarDoCatalogoNaPagina(String(id ?? ""), String(versao ?? ""));
    return false;
  },
  mod_request: ({ geracao, ...pedido } = {}) => {
    const sessao = sessaoDaPonte.atual;
    if (!sessao || !geracao || sessao.geracao !== geracao) return Promise.reject("NotConnected");
    return pelaSessao("mod_request")(pedido);
  },
  apagar_linha: pelaSessao("apagar_linha"),
  apagar_voice_room: pelaSessao("apagar_voice_room"),
  aplicar_icone_do_server: pelaSessao("aplicar_icone_do_server"),
  banir_pessoa: pelaSessao("banir_pessoa"),
  criar_linha: pelaSessao("criar_linha"),
  criar_voice_room: pelaSessao("criar_voice_room"),
  expulsar_pessoa: pelaSessao("expulsar_pessoa"),
  mover_pessoa: pelaSessao("mover_pessoa"),
  renomear_linha: pelaSessao("renomear_linha"),
  renomear_server: pelaSessao("renomear_server"),
  renomear_voice_room: pelaSessao("renomear_voice_room"),
  tirar_icone_do_server: pelaSessao("tirar_icone_do_server"),
  escolher_banner_para_recortar: () => escolherAImagemParaRecortar(),
  enviar_banner_do_servidor: ({ alca, recorte } = {}) => enviarOBannerDoServidor(alca, recorte),
  tirar_banner_do_servidor: pelaSessao("tirar_banner_do_servidor"),
  // O único que espera o servidor: o `ChannelWeighed` de volta. Uma sessão que
  // acaba antes responde `NotConnected`, como o oneshot caído do desktop.
  peso_da_linha: (args = {}) =>
    comASessao(async (sessao) => {
      const peso = sessao.esperarOPeso(args.channel);
      await pelaSessao("peso_da_linha")(args);
      const lido = await peso;
      if (!lido) return Promise.reject("NotConnected");
      return { channel: lido.channel, messages: lido.messages, authors: lido.authors, oldest_at_seconds: lido.oldest_at_seconds };
    }),
  assistir: pelaSessao("assistir"),
  pedir_quadro_chave: pelaSessao("pedir_quadro_chave"),
  // **A sala, e o áudio dentro do gesto**: o `ligar` vem antes de qualquer
  // espera, e a voz abre quando o servidor confirma a entrada.
  // **Entrar numa sala é o pedido do foco** (fronteiras §5: «um ato, não
  // dois»): a sessão que tinha a voz sai da sala dela e a voz sai com ela
  // antes de esta entrar. A sessão é pega antes de qualquer espera.
  enter_voice_room: (args) =>
    comASessao(async (sessao) => {
      const pedido = ++vozDaSessao.pedido;
      // O que este pedido abriu (o microfone do gesto) é dele até a entrada ser confirmada: qualquer saída por erro, ANTES ou DEPOIS do `await` da
      // entrada (o foco recusado, a entrada recusada), solta a captura, e só se nenhum pedido mais novo a tomou para si.
      vozDaSessao.pedindoSala = pedido;
      try {
        ligarOAudioNoGesto();
        // **A abertura do clique de LIGAR passa a este ENTRAR** (o da ligação, ou
        // o de outra sala que a reaproveitou): daqui em diante quem a solta é a
        // recusa desta entrada, ou a saída da sala, e não o fim da ligação nem o
        // relógio dela.
        const daLigacao = audioDaLigacao.dono;
        if (daLigacao && daLigacao.abertura === vozDaSessao.ligando) {
          clearTimeout(daLigacao.relogio);
          audioDaLigacao.dono = null;
        }
        if (sessao.idDaPonte && focoDaPonte !== sessao.idDaPonte) {
          await focarAVozNaPonte(sessao.idDaPonte, true);
          // A sessão que ganha a voz entra como a página está (o mudo e o
          // isolamento são da página): uma aberta depois do MUDO não sabia dele.
          acertarAsEscolhasDaSessao(sessao);
        }
        const resposta = await pelaSessaoDe(sessao, "enter_voice_room")(args);
        if (focoDaPonte === sessao.idDaPonte || !sessao.idDaPonte) conferirAVozDaSessao(sessao);
        return resposta;
      } catch (falha) {
        if (pedido === vozDaSessao.pedido && !vozDaSessao.dentro) soltarOMicrofoneDaVoz();
        throw falha;
      } finally {
        if (vozDaSessao.pedindoSala === pedido) vozDaSessao.pedindoSala = 0;
      }
    }),
  leave_voice_room: (args) =>
    comASessao((sessao) => {
      const pedido = ++vozDaSessao.pedido;
      // **O SAIR revoga a captura NO GESTO**, antes de esperar a resposta do servidor: a faixa para quando a pessoa toca, e não quando a resposta chega.
      const daFoco = focoDaPonte === sessao.idDaPonte || !sessao.idDaPonte;
      if (daFoco) soltarOMicrofoneDaVoz();
      return Promise.resolve(pelaSessaoDe(sessao, "leave_voice_room")(args)).then((resposta) => {
        // A resposta de um SAIR antigo não mexe numa reentrada que já nasceu: só o pedido mais novo confere a sala.
        if (daFoco && pedido === vozDaSessao.pedido) conferirAVozDaSessao(sessao);
        return resposta;
      });
    }),
  // O mudo e o isolamento são escolhas desta ponta (valem fora da sala), e o
  // servidor fica sabendo. **Da página inteira, e não da sessão** (o
  // `em_todas` do desktop): quem está mudo numa chamada continua mudo ao
  // trocá-la por outra noutro servidor, e o botão de cada vista diz o mesmo.
  set_muted: ({ on } = {}) =>
    comASessao((sessao) => {
      vozDaSessao.mudo = Boolean(on);
      vozDaPonte.atual?.mudo(vozDaSessao.mudo);
      return emTodasAsSessoesDaPonte(sessao, "set_muted", { on: vozDaSessao.mudo });
    }),
  set_total_isolation: ({ on } = {}) =>
    comASessao((sessao) => {
      vozDaSessao.isolado = Boolean(on);
      vozDaPonte.atual?.isolar(vozDaSessao.isolado);
      return emTodasAsSessoesDaPonte(sessao, "set_total_isolation", { on: vozDaSessao.isolado });
    }),
  // O volume de cada pessoa é da sessão, pelo apelido; o ganho vai à mistura
  // pela alça, que o `.wasm` traduz (a SSRC não chega aqui).
  set_volume: ({ nickname, percent } = {}) =>
    comASessao(() =>
      Promise.resolve(pelaSessao("set_volume")({ nickname, percent, comAudio: audioDisponivel() })).then((resposta) => {
        seguirOsVolumes().catch((falha) => console.warn("volumes na mistura:", falha));
        return resposta;
      }),
    ),
  // A busca: `buscar` lê a conversa da sessão; andar e limpar respondem sem
  // sessão, como no desktop, porque a busca é da página.
  buscar: pelaSessao("buscar"),
  // **Os cargos** (F e G, 0.17): os nove, à sessão do carimbo (a
  // `invocarNaPonte` já tirou o carimbo e escolheu a sessão), com o quadro e
  // os membros DELA, no `.wasm` (`seele-web/src/cargos.rs`). As respostas e
  // as recusas têm as formas do desktop (`CargoRecusado`, `SemQuadro`).
  pedir_cargos: pelaSessao("pedir_cargos"),
  explicar_permissoes: pelaSessao("explicar_permissoes"),
  prever_cargo: pelaSessao("prever_cargo"),
  criar_cargo: pelaSessao("criar_cargo"),
  editar_cargo: pelaSessao("editar_cargo"),
  mover_cargo: pelaSessao("mover_cargo"),
  apagar_cargo: pelaSessao("apagar_cargo"),
  atribuir_cargo: pelaSessao("atribuir_cargo"),
  revogar_cargo: pelaSessao("revogar_cargo"),
  // **Andar e limpar vão à SESSÃO** (medido pelo browser-signaling no servidor
  // real): o estado da busca fica na instância da sessão, e a da página
  // respondia `{atual: null, total: 0}`. Sem sessão, a da página responde o
  // estado vazio, como o desktop.
  busca_andar: (args) => (sessaoDaPonte.atual ? pelaSessao("busca_andar")(args) : pelaPagina("busca_andar")(args)),
  busca_limpar: (args) => (sessaoDaPonte.atual ? pelaSessao("busca_limpar")(args) : pelaPagina("busca_limpar")(args)),
  // **O som da tela que se assiste** (R17): o volume e o mudo são escolhas
  // desta ponta, que valem antes de a tela tocar; sem áudio na página, o
  // desktop responde `null` e recusa os dois ajustes.
  som_da_tela: () => comASessao(async () => (audioDisponivel() ? { volume: vozDaSessao.volumeDaTela, calada: vozDaSessao.telaCalada } : null)),
  ajustar_volume_da_tela: ({ volume } = {}) =>
    comASessao(async () => {
      if (!audioDisponivel()) return Promise.reject("NotConnected");
      vozDaSessao.volumeDaTela = Math.min(4, Math.max(0, Number(volume) || 0));
      vozDaPonte.atual?.volumeDaTela(vozDaSessao.volumeDaTela);
      return null;
    }),
  calar_a_tela: ({ calada } = {}) =>
    comASessao(async () => {
      if (!audioDisponivel()) return Promise.reject("NotConnected");
      vozDaSessao.telaCalada = Boolean(calada);
      vozDaPonte.atual?.calarATela(vozDaSessao.telaCalada);
      return null;
    }),
  // **Compartilhar a tela pelo PC** (3.10; no celular, recusado com a frase):
  // o seletor é o do navegador, chamado dentro do gesto, e a transmissão é a
  // de `compartilhar-web.js`. Sem codificador que tire um quadro de verdade,
  // o controle some (`NaoSeSabe`), como no desktop sem captura.
  fontes_de_tela: () =>
    comASessao(async () => {
      if (!(await sondarATela(await pelaPagina("codec_da_tela")({})))) return Promise.reject("ScreenShareUnavailable");
      return [{ id: 1, nome: FONTE_DO_NAVEGADOR, monitor: true, largura: Math.round(screen.width * devicePixelRatio), altura: Math.round(screen.height * devicePixelRatio) }];
    }),
  // **As prévias das fontes**: nesta casca a única fonte é o seletor do
  // navegador, e é ele quem mostra a prévia de cada tela e janela. Não há o
  // que mandar à caixa, e o cartão fica só com o nome.
  previa_de_tela: () => Promise.resolve(null),
  // A senha de um servidor fica no registro dele, nesta origem (`identidade-web.js`).
  lembra_senhas: () => Promise.resolve(true),
  senha_guardada: () => comASessao(async (sessao) => (await identidadeDaPagina()).temASenhaDoServidor(sessao.alvo?.impressao)),
  esquecer_senha_guardada: () => comASessao(async (sessao) => {
    return (await identidadeDaPagina()).esquecerASenhaDoServidor(sessao.alvo?.impressao);
  }),
  cancelar_previas_de_tela: () => Promise.resolve(null),
  permissao_de_tela: () => comASessao(async () => ((await sondarATela(await pelaPagina("codec_da_tela")({}))) ? "Concedida" : "NaoSeSabe")),
  pedir_permissao_de_tela: () =>
    comASessao(async () => ((await sondarATela(await pelaPagina("codec_da_tela")({}))) ? "Concedida" : "NaoSeSabe")),
  // O som desta página fora da captura: o `suppressLocalAudioPlayback` do
  // navegador, quando ele o tem.
  exclusao_do_som_da_captura: () => {
    if (!navigator.mediaDevices?.getDisplayMedia) return "SemCaptura";
    // Silenciar a reprodução local não prova exclusão do áudio do SEELE.
    return "NaoExcluido";
  },
  compartilhar_tela: ({ limites } = {}) =>
    comASessao((sessao) => {
      // Sem nenhum leitor de vídeo disponível, recusa antes do seletor.
      if (!temCapturaParaCodificar()) {
        return Promise.reject({ RecusaDaPonte: { comando: "compartilhar_tela", frase: FRASES_DA_TELA_NO_NAVEGADOR.recusa } });
      }
      if (!sessao.transmissao) return Promise.reject("ScreenShareUnavailable");
      const tentativa = (sessao.pedidoDeCaptura ?? 0) + 1;
      sessao.pedidoDeCaptura = tentativa;
      const comSom = limites?.com_som !== false && temSomDaTelaParaCodificar();
      // Dentro do gesto: nada espera antes do seletor.
      return navigator.mediaDevices
        .getDisplayMedia({
          video: { frameRate: { ideal: limites?.quadros_maximos ?? 30 }, height: { ideal: limites?.altura_maxima ?? 720 } },
          audio: comSom ? { suppressLocalAudioPlayback: true } : false,
          systemAudio: comSom ? "include" : "exclude",
          selfBrowserSurface: "exclude",
        })
        .then(
          (midia) => {
            // Um seletor pode responder depois de PARAR, desconectar ou trocar de sessão.
            if (sessao.pedidoDeCaptura !== tentativa || sessaoDaPonte.atual !== sessao) {
              for (const trilha of midia.getTracks()) trilha.stop();
              throw "NotConnected";
            }
            sessao.transmissao.comecar(midia, { ...limites, com_som: comSom });
            return null;
          },
          (falha) =>
            Promise.reject(
              falha && falha.name === "NotAllowedError"
                ? { RecusaDaPonte: { comando: "compartilhar_tela", frase: RECUSA_DA_CAPTURA } }
                : "ScreenShareUnavailable",
            ),
        );
    }),
  // **A câmera pelo PC** (1.0, protocolo 13; no celular, recusada com a
  // frase): quem pede a câmera ao navegador é a casca (`camera.js`, dentro do
  // gesto), e a mídia é a dela (`midiaDaCameraDaJanela`) — é com ela que a
  // casca mostra a quem a ligou a própria imagem. Daqui em diante é a transmissão da tela, com a
  // fonte da câmera. O servidor de antes do 13 recusa no `.wasm`, com o
  // `ServidorAntigo`, antes de qualquer coisa sair.
  // As medidas, a cadência e o codec da câmera, pelos degraus do `.wasm` e
  // com o teto dela (720p a 30): a mesma resposta que o núcleo dá ao aplicativo.
  codificacao_da_camera: ({ largura, altura, limites } = {}) =>
    pelaSessao("codificacao_da_tela")({ limites, fonte: "camera", largura, altura }),
  compartilhar_camera: ({ limites } = {}) =>
    comASessao(async (sessao) => {
      const midia = typeof midiaDaCameraDaJanela === "function" ? midiaDaCameraDaJanela() : null;
      const soltar = () => { for (const trilha of midia?.getTracks?.() ?? []) trilha.stop(); };
      if (!sessao.transmissao || !midia?.getVideoTracks?.().length) {
        soltar();
        return Promise.reject("ScreenShareUnavailable");
      }
      sessao.pedidoDeCaptura = (sessao.pedidoDeCaptura ?? 0) + 1;
      const tentativa = sessao.pedidoDeCaptura;
      // Um quadro de verdade saindo do codificador, antes de a sala ouvir que
      // há uma câmera: o `isConfigSupported` do Safari diz que codifica e não
      // codifica.
      if (!(await sondarOCodificadorDeVideo(await pelaPagina("codec_da_tela")({})))) {
        soltar();
        return Promise.reject({ RecusaDaPonte: { comando: "compartilhar_camera", frase: FRASES_DA_CAMERA.semCodificador } });
      }
      if (sessao.pedidoDeCaptura !== tentativa || sessaoDaPonte.atual !== sessao) {
        soltar();
        return Promise.reject("NotConnected");
      }
      // **No lugar da tela**: o `comecar` fecha a que estava no ar, e o
      // servidor troca a vaga e anuncia o fim dela à sala.
      sessao.transmissao.comecar(midia, { ...limites, com_som: false }, { camera: true });
      return null;
    }),
  parar_de_compartilhar: () =>
    comASessao(async (sessao) => {
      sessao.pedidoDeCaptura = (sessao.pedidoDeCaptura ?? 0) + 1;
      if (sessao.transmissao?.noAr) sessao.transmissao.parar();
      else await pelaSessao("parar_de_compartilhar")({});
      return null;
    }),
  ajustar_limites_da_tela: ({ limites } = {}) =>
    comASessao(async (sessao) => {
      if (sessao.transmissao?.noAr) sessao.transmissao.ajustar(limites);
      else await pelaSessao("ajustar_limites_da_tela")({ limites });
      return null;
    }),
  // Nunca erra, com ou sem sessão: só a tecla da voz.
  set_talking: ({ talking } = {}) => {
    vozDaSessao.tecla = Boolean(talking);
    vozDaPonte.atual?.tecla(vozDaSessao.tecla);
    return null;
  },
  // «Nenhum»: quem codifica é o navegador (só no PC).
  modulo_de_video_a_baixar: () => null,
  // O teste do microfone do PC (3.3, decidido em 09/10): o `getUserMedia`, com
  // o mesmo portão da voz. No celular os três primeiros são recusados
  // (`SO_NA_CASCA_LARGA`). O fechar é atendido sempre, aberto ou não:
  // `pararOTesteDeMicrofone` o chama a cada saída de ÁUDIO, e fora da sala ele
  // solta o microfone de verdade (`F4/ponte-no-pc.md`).
  abrir_teste_de_microfone: abrirOTesteNaPonte,
  estado_do_teste_de_microfone: () => vozDaPonte.atual?.estadoDoTeste() ?? null,
  monitorar_o_microfone: ({ ligado } = {}) => {
    vozDaPonte.atual?.monitorar(ligado);
    return null;
  },
  fechar_teste_de_microfone: () => (vozDaPonte.atual ? vozDaPonte.atual.fecharTeste().then(() => null) : null),
  // **O registro da janela, no console.** O desktop o escreve no `seele.log`;
  // o canal de diagnóstico do navegador está em aberto (ADR 0057, «O que este
  // ADR não decide»), e até lá ele vai aonde o inspetor o lê.
  registrar_da_janela: ({ nivel, onde, oQue, modId } = {}) => {
    const metodo = ["debug", "info", "warn", "error"].includes(nivel) ? nivel : "info";
    const doMod = modId == null ? "" : ` MOD ${modId}:`;
    console[metodo](`[${onde}]${doMod} ${oQue}`);
    return null;
  },
  apelido_local: () => guardadoNaOrigem(CHAVES_DA_ORIGEM.apelido),
  meu_retrato: () => guardadoNaOrigem(CHAVES_DA_ORIGEM.retrato),
  // Aparado e sem quebras; vazio apaga (`Preferences::set_nickname`).
  escolher_apelido_local: ({ apelido } = {}) => {
    const limpo = semQuebras(String(apelido ?? "").trim());
    const valor = limpo.trim() === "" ? null : limpo;
    if (!gravarNaOrigem(CHAVES_DA_ORIGEM.apelido, valor)) return Promise.reject("NaoGravei");
    return null;
  },
  // **É o clique que consente**, para o domínio (ADR 0053). Uma palavra só, em
  // minúsculas; um subdomínio de um liberado já está liberado.
  consentir_previa: ({ dominio } = {}) => {
    const alvo = minusculasAscii(semQuebras(String(dominio ?? ""))).trim();
    if (alvo === "" || /\s/.test(alvo)) return null;
    const lista = previasConsentidas();
    if (previaConsentida(lista, alvo)) return null;
    if (!gravarNaOrigem(CHAVES_DA_ORIGEM.previas, JSON.stringify([...lista, alvo]))) {
      return Promise.reject("não consegui gravar a escolha");
    }
    return null;
  },
  esquecer_previa: ({ dominio } = {}) => {
    const alvo = minusculasAscii(String(dominio ?? ""));
    const lista = previasConsentidas();
    const restam = lista.filter((liberado) => liberado !== alvo);
    if (restam.length === lista.length) return null;
    if (!gravarNaOrigem(CHAVES_DA_ORIGEM.previas, JSON.stringify(restam))) {
      return Promise.reject("não consegui gravar a escolha");
    }
    return null;
  },
  previas_consentidas: () => previasConsentidas(),
  // **O seletor, dentro do gesto.** Nenhum `await` antes do `click()`: o
  // navegador só abre o seletor na ativação de quem clicou, e o executor da
  // promessa roda na hora. Desistir é o `cancel`, e devolve `null`, como no
  // desktop, sem deixar a promessa pendurada.
  escolher_arquivo: async () => {
    const arquivo = await abrirOSeletor();
    return arquivo ? descreverAlca(guardarSobAlca(arquivo, arquivo.name)) : null;
  },
  // As regras e as recusas do `guardar_colado` do desktop; o `Blob` fica na
  // memória, sob uma alça, e não num arquivo temporário.
  guardar_colado: ({ tipo, base64 } = {}) => {
    const texto = String(base64 ?? "");
    const teto = REGRAS_DO_ARQUIVO.maior_colagem_bytes;
    if (texto.length > Math.floor(teto / 3) * 4) return Promise.reject("GrandeDemais");
    let binario;
    try {
      binario = atob(texto);
    } catch {
      return Promise.reject("NaoEImagem");
    }
    if (binario.length > teto) return Promise.reject("GrandeDemais");
    if (binario.length === 0) return Promise.reject("NaoEImagem");
    const bytes = Uint8Array.from(binario, (letra) => letra.charCodeAt(0));
    const extensao = Object.hasOwn(REGRAS_DO_ARQUIVO.extensao_da_colagem, String(tipo))
      ? REGRAS_DO_ARQUIVO.extensao_da_colagem[String(tipo)]
      : "";
    const nome = extensao ? `colado-${Date.now()}.${extensao}` : `colado-${Date.now()}`;
    return descreverAlca(guardarSobAlca(new Blob([bytes]), nome, true));
  },
  // Uma alça que não está aqui é o caminho que não existe do desktop.
  descrever_arquivo: ({ caminho } = {}) => descreverAlca(String(caminho ?? "")) ?? Promise.reject("NotConnected"),
  saidas: saidasDeSom,
  microfones: () => aparelhosDoTipo("audioinput", "Microfone"),
  microfone_escolhido: () => guardadoNaOrigem(CHAVES_DA_ORIGEM.microfone),
  // Grava; numa sala, a voz (3.3, lote C) reabre a captura com ele.
  escolher_microfone: ({ dispositivo } = {}) =>
    gravarNaOrigem(CHAVES_DA_ORIGEM.microfone, dispositivo == null ? null : String(dispositivo))
      ? null
      : Promise.reject("NaoGravei"),
  // Sem escolha, o VOZ, que é o que funciona com a tela travada (matriz da F8).
  modo_de_voz_escolhido: modoDeVozGuardado,
  // Grava; numa sala, a voz aberta passa a usá-lo na hora.
  set_voice_mode: ({ mode } = {}) => {
    if (!MODOS_DE_VOZ.includes(mode)) return Promise.reject(`modo de voz desconhecido: ${String(mode)}`);
    if (!gravarNaOrigem(CHAVES_DA_ORIGEM.modo, mode)) return Promise.reject("NaoGravei");
    vozDaPonte.atual?.modo(BYTE_DO_MODO[mode]);
    return null;
  },
  // Em milésimos, como as preferências do desktop; `null` volta ao padrão.
  ajustar_sensibilidade_da_voz: ({ dbfs } = {}) => {
    if (dbfs != null && !Number.isFinite(dbfs)) return Promise.reject("a sensibilidade tem de ser um número");
    const valor = dbfs == null ? null : String(Math.trunc(dbfs * 1000));
    return gravarNaOrigem(CHAVES_DA_ORIGEM.sensibilidade, valor) ? null : Promise.reject("não consegui gravar a escolha");
  },
  // A força entre 0 e 1, como o desktop; o navegador só liga ou desliga o
  // `noiseSuppression`, e a voz (3.3, lote C) o liga com qualquer força acima de 0.
  ajustar_reducao_de_ruido: ({ forca } = {}) => {
    if (forca != null && !Number.isFinite(forca)) return Promise.reject("a força tem de ser um número");
    const valor = forca == null ? null : String(Math.trunc(Math.min(1, Math.max(0, forca)) * 1000));
    return gravarNaOrigem(CHAVES_DA_ORIGEM.reducao, valor) ? null : Promise.reject("não consegui gravar a escolha");
  },
  escolher_tecla_de_falar: ({ tecla } = {}) =>
    gravarNaOrigem(CHAVES_DA_ORIGEM.tecla, tecla == null ? null : String(tecla)) ? null : Promise.reject("NaoGravei"),
  // A Permissions API: concedida, negada pelo navegador (achado 3 da matriz da
  // F8), ou não se sabe. **E a recusa que esta página já viu**: o Safari nem
  // sempre conta o microfone pela Permissions API, e depois de um «Não
  // Permitir» de verdade ela pode dizer «perguntar» ou nem responder. Sem a
  // lembrança, o aviso sumiria justo quando a sala ficou muda por isso
  // (pergunta da F8, 10/10). Uma concessão posterior vence a lembrança.
  permissao_de_microfone: async () => {
    let estado = null;
    try {
      ({ state: estado } = await navigator.permissions.query({ name: "microphone" }));
    } catch {
      estado = null;
    }
    if (estado === "granted") return "Permitida";
    if (estado === "denied" || recusaDoMicrofone.nestaPagina) return "NegadaPeloNavegador";
    return "NaoSeSabe";
  },
  saida_escolhida: () => guardadoNaOrigem(CHAVES_DA_ORIGEM.saida),
  // Grava; numa sessão, a voz (3.3) a aplica com `setSinkId`.
  escolher_saida: ({ dispositivo } = {}) =>
    gravarNaOrigem(CHAVES_DA_ORIGEM.saida, dispositivo == null ? null : String(dispositivo))
      ? null
      : Promise.reject("NaoGravei"),
  // A apresentação pertence ao palco: API genérica ou vídeo nativo no iPhone.
  // A chamada continua dentro do gesto, antes de qualquer espera.
  tela_cheia: ({ ligada } = {}) => trocarTelaCheiaDoNavegador(ligada),
  // **Numa aba nova, que não leva a página junto.** Sem `await` antes do
  // `open`: o navegador só abre a aba dentro do gesto de quem clicou.
  abrir_no_navegador: ({ url } = {}) => {
    const { alvo, recusa } = enderecoQuePodeSair(String(url ?? ""));
    if (recusa) return Promise.reject(recusa);
    window.open(alvo, "_blank", "noopener,noreferrer");
    return null;
  },
  // **O teste de conexão, numa aba nova da mesma origem**, que não leva esta
  // página junto: a tentativa aberta e as sessões continuam aqui. Sem `await`
  // antes do `open`, pela razão de cima.
  //
  // **Sem `noopener` na abertura, e com ele logo depois.** Com `noopener` o
  // `open` devolve `null` sempre, e a aba que o navegador bloqueou seria igual
  // à que abriu: o botão falharia calado. Sem ele, `null` é a recusa do
  // navegador, e a tela diz o endereço. A aba que abriu perde o `opener` na
  // linha seguinte, antes de a página dela carregar.
  abrir_o_teste_de_rede: ({ erro } = {}) => {
    const endereco = enderecoDoTesteDeRede(erro);
    const aba = window.open(endereco, "_blank");
    if (!aba) return Promise.reject({ NavegadorNaoAbriu: { endereco } });
    try {
      aba.opener = null;
    } catch {
      // Um navegador que já a pôs noutro grupo não deixa escrever: já está solta.
    }
    return null;
  },
});

// ------------------------------------------------------------------- os verbos

/** Quantas vezes a casca chamou cada comando. */
const CHAMADAS_DA_PONTE = new Map();

/** Quantas vezes cada comando voltou recusado, a fazer ou desconhecido. */
const CONTAS_DA_PONTE = new Map();

/** Conta, e diz no console da primeira vez. */
function anotarNaPonte(comando, como, valor) {
  const contas = CONTAS_DA_PONTE.get(comando) ?? { recusas: 0, aFazer: 0, desconhecido: 0 };
  contas[como] += 1;
  CONTAS_DA_PONTE.set(comando, contas);
  if (contas[como] === 1) console.warn(`ponte: \`${comando}\``, valor);
  return Promise.reject(valor);
}

/** O `invoke` do navegador. */
async function invocarNaPonte(comando, args) {
  CHAMADAS_DA_PONTE.set(comando, (CHAMADAS_DA_PONTE.get(comando) ?? 0) + 1);
  const neutro = NEUTROS_DE_QUEM_NAO_HOSPEDA.get(comando);
  if (neutro) return structuredClone(neutro.resposta);
  const frase =
    RECUSAS_NOMEADAS.get(comando) ??
    (CASCA_DA_PONTE === "celular" ? SO_NA_CASCA_LARGA.get(comando) : undefined);
  if (frase !== undefined) {
    return anotarNaPonte(comando, "recusas", { RecusaDaPonte: { comando, frase } });
  }
  const tarefa = AINDA_A_FAZER.get(comando);
  if (tarefa !== undefined) {
    return anotarNaPonte(comando, "aFazer", { AindaNaoNoNavegador: { comando, tarefa } });
  }
  if (!Object.hasOwn(ATENDIMENTOS_DA_PONTE, comando)) {
    return anotarNaPonte(comando, "desconhecido", { ComandoDesconhecido: { comando } });
  }
  // **O carimbo escolhe a sessão** (E3). Tirado dos argumentos — o `.wasm` e
  // os corpos daqui não o conhecem — e posto como a sessão do pedido durante a
  // parte síncrona do atendimento, que é onde todo corpo pega a sessão.
  const { carimbo, ...semCarimbo } = args ?? {};
  let doPedido = null;
  if (carimbo && typeof carimbo.sessao === "number" && !SEM_SESSAO_DO_CARIMBO.has(comando)) {
    doPedido = sessoesDaPonte.get(carimbo.sessao) ?? null;
    if (!doPedido) return Promise.reject("NotConnected");
    const agora = doPedido.geracaoDoEnlace ?? 1;
    if ((carimbo.geracao ?? agora) < agora) {
      return Promise.reject({ SessaoNaoConfere: { esperado: agora, veio: carimbo.geracao } });
    }
  }
  const antes = sessaoDoPedido;
  sessaoDoPedido = doPedido ?? sessaoDoPedido;
  try {
    return ATENDIMENTOS_DA_PONTE[comando](
      SEM_SESSAO_DO_CARIMBO.has(comando) ? (args ?? {}) : semCarimbo,
    );
  } finally {
    sessaoDoPedido = antes;
  }
}

/**
 * Os comandos cujo `carimbo` é o argumento deles (a sessão a que se refere), e
 * não a sessão do pedido: trazer a voz, sair de uma sessão.
 */
const SEM_SESSAO_DO_CARIMBO = new Set(["meu_codigo", "amigos", "imagens_do_amigo", "contatos_da_agenda", "adicionar_amigo", "tirar_dos_amigos", "dar_nome_na_agenda", "bloquear", "estado_da_sala", "receber_ligacoes", "atender", "recusar", "encerrar_a_ligacao", "focar_voz", "encerrar_sessao", "connect", "sessoes", "foco_de_voz", "ver_sessao"]);

/** Quem ouve cada evento. */
const OUVINTES_DA_PONTE = new Map();

/** O `listen` do navegador: devolve, como o do Tauri, a promessa do desligar. */
function ouvirNaPonte(evento, aoOuvir) {
  let ouvintes = OUVINTES_DA_PONTE.get(evento);
  if (!ouvintes) {
    ouvintes = new Set();
    OUVINTES_DA_PONTE.set(evento, ouvintes);
  }
  const ouvinte = (payload) => aoOuvir({ event: evento, id: 0, payload });
  ouvintes.add(ouvinte);
  return Promise.resolve(() => {
    ouvintes.delete(ouvinte);
  });
}

/** Emite um evento para quem o ouve, como o `emit` do Rust. */
function emitirNaPonte(evento, payload) {
  for (const ouvinte of [...(OUVINTES_DA_PONTE.get(evento) ?? [])]) ouvinte(payload);
}

if (PONTE_NO_LUGAR_DO_TAURI) {
  document.documentElement.dataset.casca = CASCA_DA_PONTE;
  if (CASCA_DA_PONTE === "larga") ouvirOArraste();
  window.__TAURI__ = Object.freeze({
    core: Object.freeze({ invoke: invocarNaPonte }),
    event: Object.freeze({ listen: ouvirNaPonte }),
  });
}
