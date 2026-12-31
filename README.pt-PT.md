# Palco

[English](README.md) · **Português (Portugal)** · [Español](README.es.md)

Livro de cifras de código aberto para músicos, para Android e computador (Linux, Windows).
Cifras (ChordPro e outros textos com acordes por cima da letra), alinhamentos, transposição, capo,
instrumentos transpositores, estilos de acordes, metrónomo (luz intermitente + som), afinador cromático
(microfone), gerador de notas, diagramas de acordes (guitarra/ukulele/piano), desenho à mão,
ordem das secções (Flow), reciclagem, histórico de atuações, restauro de cópias, importação da internet, rolagem automática, notas autocolantes,
mensagens no ecrã, teclas para pedais, importação e exportação. A interface foi feita para ecrãs de
telemóvel e passa a dois painéis em tablets e computadores.

E ainda: partituras (PDF e imagens) com viragem de meia página e ligações de repetição, faixas de acompanhamento, pad,
bateria, gravador de ensaios, ligação à banda por WiFi (líder e seguidores), pedais MIDI,
sincronização na nuvem por WebDAV, sincronização entre computador e tablet por WiFi, um Estúdio IA no computador (gravação → cifra, com os acordes conferidos arrastando-os), um projetor de letras para uma TV ou segundo ecrã, modo palco (uma secção de cada
vez, com o projetor a acompanhar), procurar e substituir, relatório de utilização CCLI e perfis de definições.

Um manual dentro da app explica tudo o que ela faz: o Palco propõe-no na primeira abertura e fica sempre em Mais ▸ Definições ▸ Manual.

| Música | Biblioteca | Modo palco | Definições (em francês) |
|---|---|---|---|
| ![música](screenshots/song.png) | ![biblioteca](screenshots/library.png) | ![palco](screenshots/stage-mode.png) | ![definições](screenshots/settings-french.png) |

Descarregue na página Releases: a app Android (APK); para Linux, o `.deb` (Ubuntu, Debian, Mint, Pop!_OS), o `.rpm` (Fedora, openSUSE), a `.AppImage` (qualquer distribuição: torne-a executável e abra-a), o pacote Arch ou o `.tar.gz` (descompacte e execute `./install.sh`) — distribuições de 2024 em diante; para Windows, o instalador `-setup.exe`.

## Novidades

### 0.9.0

- **Um manual dentro da app**: 18 capítulos explicam, passo a passo, tudo o que o Palco faz. É proposto na primeira vez que a app abre, logo a seguir à língua, e fica em Mais ▸ Definições ▸ Manual, com pesquisa. Em português, inglês, francês e espanhol.
- **Um ícone novo**: um tablet com notas musicais.

### 0.8.1

- **Barra de cima mais arrumada**: os ícones ficam todos à esquerda, e a bateria e as horas à direita, com os números do mesmo tamanho.
- **Pedais de virar página**: manter o pedal (ou uma tecla) carregado passa agora só uma página ou uma música. Antes podia saltar músicas. A janela do projetor segue a mesma regra.
- **Nome do pedal**: a página dos pedais mostra o nome do pedal ligado sem palavras a mais.

### 0.8.0

- **Um visual novo**: azul-noite e âmbar, com ícones próprios do Palco, barra lateral no computador e barra em baixo no tablet. A página guarda o espaço para a música, e as cores e a barra podem mudar-se em Estilo.
- **A música no topo**: título grande, com o BPM, o compasso e o tom sempre à vista. Toque em qualquer um para o alterar. Quando a música não tem o tom escrito, a app descobre-o pelos acordes.
- **Música seguinte, horas e bateria**: num alinhamento, a barra de cima mostra sempre a música seguinte, ou "Fim" na última, e a barra dos ícones mostra as horas e a bateria.
- **Cópia de segurança automática**: escolha uma pasta, como a Dropbox no computador ou o Google Drive no tablet, e o Palco guarda lá a cópia sozinho. Também pode guardar uma quando quiser e restaurá-la do mesmo sítio.
- **Pedais de virar página**: a página mostra um desenho do modelo do seu pedal, e cada gatilho acende quando tem uma ação.
- **Cifra Club**: procurar e importar cifras volta a funcionar. Se o navegador do tablet bloquear, o Palco abre-se de novo sozinho e acaba a importação.
- **Utilitários por secções**: esta música, adicionar, ferramentas, ligações, biblioteca e definições, cada coisa no seu sítio.

### 0.7.3

- **Músicas só com letra**: ao adicionar músicas, no computador e no tablet, já pode adicionar só a letra, sem acordes.
- **Estúdio IA, letra da internet**: quando o vídeo do YouTube ou a faixa do Spotify não traz letra, a app procura-a online, em muitas fontes ao mesmo tempo, e pode conferi-la antes de a usar.
- **Estúdio IA, adicionar e remover acordes**: onde arrasta os acordes para a sílaba certa, já pode também adicionar um acorde, trocá-lo ou removê-lo antes de criar a música.
- **Acabaram as páginas só com o título**: o nome e o autor ficam junto do início da cifra.
- **Pesquisa no Spotify**: quando o site falha por um momento, a app volta a tentar sozinha.

### 0.7.2

- **As gravações ficam no computador**: a sincronização (WiFi ou cabo USB) e a nuvem continuam a levar cifras, alinhamentos, PDF e imagens para o tablet ou telemóvel, mas já não levam os ficheiros de áudio. O computador mantém as suas gravações mesmo que a cifra seja alterada no tablet.
- **Pacotes Linux completos**: o `.deb`, o `.rpm` e o pacote Arch já trazem tudo o que a app precisa, incluindo o que a importação de cifras da internet usa.

### 0.7.1

- **Ficheiros do computador no tablet**: partituras, PDF e áudios anexados num computador Windows já abrem no tablet depois de sincronizar, restaurar uma cópia ou usar a nuvem. Se faltavam, sincronize mais uma vez.
- **As partituras aparecem sozinhas** quando o ficheiro chega, sem reiniciar; se o ficheiro não está no aparelho, a página diz isso.
- **Aparelhos encontrados no WiFi**: um computador Windows com várias placas de rede já é encontrado sozinho, e a lista retira os aparelhos que já saíram.
- **Sincronizar pelo cabo USB**: sem WiFi, o tablet e o computador já sincronizam pelo cabo USB. Ligue-o, toque em «Ligar o cabo USB» em Utilitários › Computador e tablet, active a ligação USB e escolha o computador marcado «cabo USB».
- **Bateria**: o metrónomo e o gerador de notas largam o som depois de parados, e uma página que não se consegue mostrar já não mantém o ecrã a trabalhar.
- **Restaurar no telemóvel ou tablet**: os ficheiros escolhem-se no seletor do sistema, em vez de uma pasta a que ninguém chegava; as cópias guardadas no Android mantêm o nome `.palcobackup`, e assim o computador também as encontra; os símbolos e setas que apareciam como quadrados vazios estão corrigidos.

### 0.7.0

- **Um toque da pesquisa à música**: pesquisar online mostra a lista das cifras encontradas em todos os sites; tocar numa do Cifra Club traz a cifra logo para a app, sem navegador. Também no computador (Windows), com os anúncios e rastreadores do site bloqueados.
- **Spotify no Estúdio AI** (computador): pesquise no Spotify por música, artista ou endereço e toque numa faixa; o áudio é obtido com o spotDL (que encontra a mesma música no YouTube) e analisado como qualquer outra gravação.
- **Windows**: a placa gráfica é usada por omissão; escolher ficheiros e guardar PDF, imagens, cifras, listas e cópias abre a janela do próprio sistema; imprimir abre o PDF pronto a imprimir; o ecrã não se apaga com uma música aberta; a bateria aparece; F11 é ecrã inteiro; a janela volta ao sítio onde estava; pode largar nela PDF, imagens e cifras; abrir uma cifra ou cópia com o Palco leva-a à janela que já está aberta.
- **Tablaturas**: as linhas de tablatura de uma cifra importada são mantidas, na página e no PDF, com os acordes por cima; Estilo ▸ "Mostrar tablaturas" esconde-as. A transposição muda os acordes, não a tablatura, e a página avisa disso.
- **Mais fluido**: painéis, páginas e deslocamento movem-se sem saltos no telemóvel e no computador.
- **Endereços do YouTube que falhavam**: no Estúdio AI, a obtenção do áudio tenta outra vez sozinha quando o YouTube recusa, e mantém atualizado o programa que o obtém.
- **Android, só desta vez**: este APK está assinado com uma chave nova, por isso o Android não o instala por cima de um Palco antigo. Primeiro guarde uma cópia ("Guardar cópia no Google Drive, Dropbox…"), desinstale a app antiga, instale esta e restaure a cópia a partir do ficheiro.

### 0.6.0

- **Partes novas com nomes seus** no Estúdio AI: "+ Nova parte" marca dois compassos a partir de onde está; além dos tipos habituais, escreva um nome ("Interlúdio", "Rap"…) e marque-o. Cada nome tem a sua cor e é o título na cifra.
- **Refrão, pré-refrão e ponte melhores**: o Estúdio AI usa agora o que se repete nas palavras e na sequência de acordes para distinguir o refrão das linhas que levam a ele (pré-refrão) e das que vêm depois (ponte).
- **Acordes a tempo**: com o modelo ChordMini, os acordes já não são puxados para as barras de compasso, o que fazia alguns mudarem um acorde antes.
- **Palavras nas sílabas cantadas**: cada palavra começa na sílaba ouvida na voz separada; as palavras da letra que não foram ouvidas vão para onde a voz as canta.
- **Letras que dão o refrão uma só vez**: a letra da descrição de um vídeo (ou colada) que escreve cada refrão só uma vez é agora posta em todas as vezes que é cantado, as linhas mal ouvidas ficam com as palavras certas e as linhas que faltam na letra ficam como foram ouvidas. Letras com nomes de partes ("Refrão:") mantêm essas partes.

### 0.5.9

- **Escolher que alinhamentos importar**: quando uma cópia (SongbookPro, OnSong, OpenSong) tem vários alinhamentos, uma janela mostra-os todos assinalados, com as primeiras músicas de cada um; importe todos, só os que assinalar, ou nenhum. Cada alinhamento mantém as músicas pela ordem que tinham, e todas as músicas ficam na biblioteca.

### 0.5.8

- **Editar com os acordes por cima da letra**: o editor de músicas mostra os acordes numa linha própria, por cima de cada sílaba e sem parênteses, como numa cifra normal. Só as linhas que alterar são lidas de novo, e as letras escritas numa linha de acordes mantêm os acordes seguintes no sítio certo. O botão "Acordes entre [ ]" volta à forma antiga.

### 0.5.7

- **Tocar no tom para o mudar**: na vista da música, o tom no topo ("Tom de G") está sublinhado; toque nele e abre-se uma pequena caixa com −/+ e os 12 tons, e os acordes mudam logo.

### 0.5.6

- **Os acordes do Estúdio IA vêm agora mesmo do ChordMini**: nas versões 0.5.4 e 0.5.5 o modelo de acordes não conseguia arrancar depois do modelo de voz (só se pode abrir um motor de IA por execução), e era usado o método antigo sem qualquer aviso. Agora todos os modelos partilham um motor, e uma segunda análise na mesma sessão também funciona.
- **Arrastar as partes**: na linha de tempo do Estúdio IA, arraste a margem de uma parte ou a parte inteira; as partes ao lado encolhem ou crescem com ela. Uma parte pode ser apagada (a do lado ocupa o seu lugar). Marcar um trecho muda só esse trecho; os outros sítios onde parece repetir-se são sugeridos, não alterados.
- **Zoom**: a roda do rato sobre a onda, ou as lupas, ampliam a linha de tempo; uma barra fina mostra em que ponto da música está.
- **Conferir os acordes com a gravação**: a mesma linha de tempo (clique para tocar a partir daí), a palavra que está a ser cantada iluminada a amarelo como num karaoke, um clique num acorde toca desde um pouco antes, as opções de um acorde abrem mesmo ao lado dele, e a barra de espaço toca e pausa.
- **Anular e refazer**: botões de seta e Ctrl+Z / Ctrl+Y no editor de músicas (telemóvel e computador), nas partes do Estúdio IA e na conferência de acordes.
- **Cifras mais limpas**: uma linha de acordes que se repete é escrita uma só vez com o número de vezes ("[Am] [F] [Dm] [G] x4"); dois refrões seguidos são um só refrão; os acordes tocados entre linhas cantadas já não se perdem.

### 0.5.5

- **Versão no Acerca**: o ecrã Acerca mostra a versão do Palco que tem.

### 0.5.4

- **Melhores acordes no Estúdio IA**: os acordes vêm agora do modelo de reconhecimento de acordes [ChordMini](https://github.com/ptnghia-j/ChordMini) (MIT), executado no computador. Os refrões repetidos recebem os mesmos acordes muito mais vezes do que antes, e continua a poder conferir o sítio de cada um arrastando-o.
- **Botão de editar na música**: um ícone de chave-inglesa na barra de cima abre no editor a música que está a ver.
- **Mais opções em todo o lado**: uma linha curta por baixo das listas de músicas diz para manter o dedo numa música (ou clicar com o botão direito) para ver mais opções, e as músicas dentro de alinhamentos e pastas também as têm agora: editar, favorita, adicionar a outro alinhamento ou pasta.
- **Enviar para o Cifra Club**: Partilhar ▸ "Enviar para o Cifra Club" copia a cifra com os acordes por cima da letra e abre a página do Cifra Club para enviar cifras, para a colar lá (o site não permite que as apps enviem cifras diretamente).
- **Músicas das pastas para os alinhamentos**: ao adicionar músicas a um alinhamento pode escolhê-las pasta a pasta, e uma música dentro de uma pasta pode ser adicionada a um alinhamento a partir do seu menu (toque longo ou botão direito).

### 0.5.3

- **Corrigir os acordes arrastando-os**: o Estúdio IA volta a sugerir os acordes e, antes de criar a música, mostra cada acorde numa caixa por cima da letra: arraste-o com o rato para a sílaba certa, clique numa letra para acrescentar um acorde, ou clique num acorde para o apagar ou mudar. O editor de músicas tem a mesma vista ("Mover acordes com o rato" no computador, com o dedo em telemóveis e tablets).

### 0.5.2

- **O Estúdio IA escreve só a letra**: deixou de sugerir os acordes (as sugestões não eram boas o suficiente); continua a separar a voz, escrever a letra e encontrar as partes e o andamento, e os acordes são acrescentados no editor.

### 0.5.1

- **Acordes na sílaba exata**: o Estúdio IA ouve agora onde começa cada sílaba na voz separada, e põe cada mudança de acorde na sílaba que está a ser cantada nesse momento, mesmo a meio de uma palavra ("choco[G]latinho").
- **Melhores acordes no Estúdio IA**: a batida é encontrada com mais segurança (músicas com acentos 3+3+2 já não ficam com dois terços do andamento), e as partes que voltam (um refrão) são comparadas entre si, para que todos os refrões tenham os mesmos acordes.
- **Um acorde só é escrito onde muda**: um acorde que ainda soa do fim de uma linha não é escrito outra vez no início da seguinte.
- **Correções**: o instalador do Windows é criado com ferramentas mais recentes; as músicas de exemplo nos testes são inventadas.

### 0.5.0

- **Cópias para o Google Drive, Dropbox…**: Utilitários ▸ "Guardar cópia no Google Drive, Dropbox…" guarda tudo (músicas, alinhamentos, partituras e faixas) num só ficheiro, onde quiser; Restaurar ▸ "de um ficheiro" traz tudo de volta.
- **Escolher a língua** na primeira vez que a app abre.
- **Pacotes Linux para todas as distribuições**: .deb (Ubuntu, Debian, Mint…), .rpm (Fedora, openSUSE…), AppImage (qualquer distribuição, sem instalar), pacote Arch e .tar.gz. Instalador do Windows criado automaticamente no GitHub.
- **Biblioteca mais segura**: se o ficheiro da biblioteca não puder ser lido, é posto de lado e recupera-se a cópia mais recente, em vez de as músicas de exemplo serem guardadas por cima.
- **Correções**: nenhuma palavra-passe dentro dos perfis enviados para a nuvem; a sincronização na nuvem já não duplica músicas editadas nem traz de volta as apagadas; a ligação à banda já não perde mensagens lentas e os seguidores usam o tom do líder; a alternativa da importação da internet funciona em todas as línguas.
- **Sustenidos ou bemóis**: em Estilo ▸ Acordes escolha manter os acordes como foram escritos, ou mostrá-los todos com bemóis (D# → Eb, D#m → Ebm) ou todos com sustenidos (Eb → D#); o tom, os baixos e os PDFs impressos seguem a escolha.
- **Cópias do OnSong**: uma cópia feita no OnSong (`.backup`) traz agora as músicas e também os alinhamentos (pela sua ordem, com o tom de cada música no alinhamento) e os livros (como pastas).

### 0.4.0

- **Versão para computador (Linux; Windows a seguir)**: a mesma app abre numa janela larga no PC, com entrada no menu e ícone (`packaging/linux/make-package.sh` cria o pacote).
- **Estúdio IA (computador)**: dê-lhe um MP3/WAV (largue-o na janela) ou cole um link (YouTube e outros sites, através do yt-dlp), ou procure no Spotify por música, artista ou álbum e escolha a faixa (através do spotDL). Separa a voz dos instrumentos, escreve a letra, encontra andamento, tom, compasso e acordes, e sugere as partes. Depois pergunta se o refrão que encontrou está certo, e marca versos, refrão, ponte, solo… arrastando com o rato sobre a onda. "Criar a música" acrescenta a cifra com a gravação anexada (e, se quiser, uma cópia sem a voz para tocar por cima).
- **Estúdio IA na placa gráfica**: a separação da voz e a letra são feitas na placa gráfica do computador (NVIDIA, AMD ou Intel) quando existe uma — uma música de 3 minutos demora agora cerca de 20 segundos em vez de quase quatro minutos. Sem placa continua a funcionar no processador.
- **Estúdio IA, melhores acordes e mais rápido**: os acordes caem na sílaba onde mudam e cada linha começa com o seu acorde; a análise salta os trechos instrumentais (cerca de um terço mais rápida, e com menos palavras inventadas).
- **Estúdio IA, letra a partir do vídeo**: com um link do YouTube, a letra escrita na descrição do vídeo é encontrada e usada (pode conferi-la ou limpá-la).
- **Estúdio IA, a letra certa**: cole a letra que tem e a app põe cada palavra onde foi cantada, mantém as suas linhas, encontra refrão, pré-refrão e ponte a partir das estrofes, e põe os acordes por cima.
- **Computador e tablet** (Utilitários): as mesmas músicas, alinhamentos e anexos nos dois por WiFi, sem nuvem — emparelhe uma vez com um código de 4 algarismos. Uma mudança de um lado chega ao outro (as gravações de áudio ficam no computador), uma música apagada vai para a reciclagem nos dois, e se ambos mudaram a mesma música ficam as duas versões. Um aparelho também pode controlar o outro (mesma música, página e posição).

### 0.3.0

- **O modo palco funciona em todas as músicas**: as músicas sem nomes de secção mudam agora estrofe a estrofe, e as linhas antes do primeiro nome são divididas da mesma forma.
- **Cada parte aparece inteira**: uma parte tem sempre pelo menos quatro linhas (as estrofes curtas são juntas), e o texto encolhe o necessário para nada ficar cortado.
- **Botão do tamanho do texto**: uma lupa na barra de cima com A− / A+, um cursor e "Repor 100%"; juntar ou afastar dois dedos sobre a música faz o mesmo. Cada música lembra-se do seu tamanho.
- **Tipo de letra moderno**: a app usa agora a Inter; o aspeto antigo continua em Estilo ▸ Texto ▸ Tipo de letra ("Clássica").
- **Mais nomes de secção reconhecidos**: "Refrão", "refrão 1", "Verso 3", "1ª Estrofe", "Pré-Refrão", "Refrão Final", "[Chorus]", `{c: Ponte}`, V1/C2 e muitos mais, com ou sem dois pontos, em português, inglês, espanhol e francês.

### 0.2.0

- **Importar de outras apps de cifras**: cópias do SongbookPro (`.sbp`, `.sbpbackup`) com os seus
  alinhamentos, pastas de bandas, tons, tons por alinhamento e transposição; ficheiros ChordPro com várias músicas;
  músicas, alinhamentos e cópias `.osb` do OpenSong; ficheiros OnSong; ZIPs de ficheiros de músicas. Podem escolher-se
  vários ficheiros de uma vez.
- **Livros de cifras em PDF passam a músicas**: cada música de um PDF é encontrada e acrescentada pela ordem, com título,
  artista, tom, capo, andamento, secções, letra e acordes por cima das sílabas certas. Os PDFs digitalizados
  e as pautas ficam como partitura.
- **Alinhamento a partir de uma importação**: quando entram duas ou mais músicas, a app pergunta se quer fazer um alinhamento
  com elas por essa ordem, e que nome lhe dar.
- **Botão do modo de vista** na barra de cima: rolagem, páginas, palco (uma secção de cada vez) ou a
  partitura da música.
- **Alinhamento em uso** mostrado pelo nome na barra de baixo (toque nele para ver o alinhamento).
- **Cada alinhamento tem o seu próprio tom**: mudar o tom com um alinhamento em uso muda-o só nesse
  alinhamento; a música e os outros alinhamentos mantêm o seu.
- "Importar ficheiros" está também no ecrã Adicionar músicas.

### 0.1.0

Primeira versão: cifras, alinhamentos e pastas, transposição e capo, metrónomo, afinador,
partituras, faixas de acompanhamento, ligação à banda, projetor, modo palco e interface em quatro línguas.

## Importar

Músicas ▸ importar (ou Utilitários ▸ pasta de importação) recebe ficheiros de outras apps de cifras e transforma
cada música numa música nova: ChordPro (`.cho`, `.chordpro`, `.chopro`, `.pro`, com várias músicas por
ficheiro), OnSong (`.onsong`), músicas, alinhamentos e cópias `.osb` do OpenSong, cópias do SongbookPro
(`.sbp`, `.sbpbackup`, com os seus alinhamentos e pastas), ZIPs de ficheiros de músicas e pacotes do Palco.
Um livro de cifras em PDF é lido música a música — título, artista, tom, capo, andamento, secções, letra e os
acordes por cima das sílabas certas — e cada música é acrescentada pela ordem. Os PDFs digitalizados e
as pautas ficam como partitura.

## Línguas

A app abre em inglês. Utilitários (botão da roda dentada) ▸ Idioma muda entre English,
Português (Portugal), Français e Español. Todo o texto da interface está em
`src/i18n/strings.tsv` — uma linha por texto: português (como está escrito no código), inglês,
francês e espanhol, separados por tabulações. Para acrescentar uma língua, junte lá uma coluna e o nome dela a
`LANGUAGES` em `src/i18n.rs`. No código, `tr("…")` traduz um texto e `crate::tf!("…{n}…")`
traduz um modelo de `format!`.

## Licença

MIT — ver `LICENSE`. O Palco é um projeto independente, sem ligação a qualquer outra app de cifras;
lê formatos de ficheiro comuns (ChordPro, texto `.onsong`, músicas OpenSong) para se poderem trazer as bibliotecas.

## Computador (usado para verificações)

    cargo build
    ./target/debug/palco                         # arranque normal
    ./target/debug/palco --screenshot out.png    # desenha ~120 fotogramas, guarda a janela e sai
    PALCO_LANG=fr ./target/debug/palco           # arranca noutra língua (en, pt, fr, es)
    ./target/debug/palco --open songs            # arranca num ecrã (songs, sets, style, playback, tuner, diagrams,
                                                 # tones, trash, history, flow, restore, web, drawing, folder, folderpick, bandset, ...)
                                                 # groups, artist, files, band, midi, cloud, projector,
                                                 # replace, usage, cavaquinho, solfege, profiles,
                                                 # lyricsonly, chordsonly, sectioncolors, tunerguitar, stage, stage2;
                                                 # com --screenshot também: page2, fitpage, sheet, sheethalf
                                                 # (sheet/sheethalf imprimem a música atual em PDF e mostram-na como partitura)

As músicas ficam na pasta de dados do utilizador (`Palco/library.json`); as exportações perguntam onde guardar, a começar em `Documents/Palco`.

## Android

O mesmo crate compila como biblioteca Android (`android_main` em `src/lib.rs`, eframe com
`android-native-activity`). Cada release do GitHub traz um APK pronto (Android 8+; com ARM de 64 bits, ARM de 32 bits e x86_64),
assinado com uma chave de teste: copie-o para o telemóvel e autorize "instalar apps desconhecidas".

Compilar de novo (ferramentas instaladas nesta máquina na pasta do utilizador: SDK/NDK em `~/Android/Sdk`,
Java para assinar em `~/.local/palco-tools/jre`):

    export ANDROID_HOME=~/Android/Sdk ANDROID_NDK_ROOT=~/Android/Sdk/ndk/27.3
    export PATH=~/.local/palco-tools/jre/bin:$PATH
    export CARGO_APK_RELEASE_KEYSTORE=~/.android/debug.keystore CARGO_APK_RELEASE_KEYSTORE_PASSWORD=android
    cargo apk build --lib --release        # -> target/release/apk/palco.apk

No Android o desenho é feito com wgpu (Vulkan / OpenGL ES). Testado num emulador de tablet Android 13 (1280×800):
abre, desenha, não fica por baixo da barra de tarefas e os toques funcionam. Uma falha no arranque fica registada em `adb logcat -s Palco`
e em `last-error.txt` na pasta privada da app.

Escrita: o teclado do sistema passa por um pequeno auxiliar em Java (`android/Ime.java`), para que
letras como ç, ã e é funcionem. `android/Web.java` abre páginas que recusam apps (Cifra Club) num
navegador escondido com os anúncios bloqueados. `android/Files.java` abre o seletor de ficheiros do sistema, "guardar como",
a partilha e a impressão; `android/Midi.java` comunica com aparelhos MIDI por USB e Bluetooth. A forma compilada, `android/palco-ime.dex`, está no repositório; depois
de mudar um ficheiro Java execute `android/build-dex.sh` (precisa de Java e do jar do compilador do Eclipse em
`~/.local/palco-tools/ecj`).

O afinador precisa da autorização do microfone (declarada no manifesto; autorize-a nas
definições da app no telemóvel se não for pedida).

## Computador: Estúdio IA e sincronização

O Estúdio IA só funciona no computador. Na primeira utilização descarrega três modelos para
`~/.local/share/Palco/modelos` (cerca de 650 MB): MDX-Net "Voc_FT" (separação da voz, executado com ONNX Runtime),
Whisper large-v3-turbo (letra, executado com whisper.cpp) e o modelo de acordes BTC do ChordMini
([ChordMini](https://github.com/ptnghia-j/ChordMini), MIT, convertido para ONNX e guardado nas releases
deste projeto; a sua entrada, um espectro constant-Q como o do librosa, é calculada em Rust). A partir daí tudo funciona sem internet.
Os links são descarregados com [yt-dlp](https://github.com/yt-dlp/yt-dlp) e, para o YouTube, [Deno](https://deno.com) (ambos descarregados na primeira utilização). As faixas do Spotify vêm pelo [spotDL](https://github.com/spotDL/spotify-downloader), que vai buscar o áudio da faixa correspondente ao YouTube Music, e pelo [FFmpeg](https://ffmpeg.org) (cerca de 170 MB na primeira utilização). Use só
gravações que tem o direito de usar.

    ./target/release/palco --analyse song.mp3 [pasta dos modelos] [língua]   # cifra sem abrir a janela

Sincronização entre aparelhos: o computador escuta na porta TCP 48732 e anuncia-se na UDP 48730
(a mesma porta de anúncio da ligação à banda). O tablet envia a sua biblioteca; o computador junta-a com
o que ambos tinham na última sincronização (a três vias) e os dois ficam com o resultado.

Placa gráfica: a compilação normal (`gpu` vem ligado) executa o Whisper na placa gráfica através do Vulkan e a separação
da voz através do WebGPU do ONNX Runtime (Dawn, BSD-3-Clause; `libwebgpu_dawn.so` /
`webgpu_dawn.dll` tem de estar ao lado do programa). Ambos recorrem ao processador se for preciso; `PALCO_GPU=off`
força-o, `PALCO_TIMES=1` mostra quanto demora cada etapa. Para compilar são precisos o Vulkan SDK (`VULKAN_SDK`) e a
libclang (`LIBCLANG_PATH`) para as ligações ao whisper.cpp; `cargo build --no-default-features`
compila sem isso. O `glslc` dos SDKs recentes recusa um dos shaders do whisper.cpp ao otimizar; compile
esse shader sem `-O`, retire o `OpExecutionMode … RoundingModeRTE` repetido e execute `spirv-opt -O`.

Pacote Linux: `packaging/linux/make-package.sh` → `dist/palco-<versão>-linux-x86_64.tar.gz`
(programa, biblioteca da placa gráfica, ícone, entrada no menu e `install.sh` para a pasta do próprio utilizador). O script compila o
whisper.cpp para qualquer PC com AVX2 (`GGML_NATIVE=OFF`) numa pasta de compilação própria.
`packaging/linux/make-packages.sh` cria todos os pacotes Linux (.deb, .rpm, .AppImage, Arch, .tar.gz).
Windows: `.github/workflows/build.yml` compila o `palco.exe` nas máquinas Windows do GitHub e cria o instalador
com o Inno Setup (`packaging/windows/palco.iss`); também executa os testes a cada push.

## Som no Linux

A versão para computador precisa do pacote de desenvolvimento do ALSA para compilar (`sudo apt install libasound2-dev pkg-config`
em Debian/Ubuntu).

Verificação real da importação da internet (precisa de rede): `cargo test --lib live_ -- --ignored --nocapture`.

## Créditos

- Estúdio IA, descarregado na primeira utilização (não faz parte deste repositório): [whisper.cpp](https://github.com/ggerganov/whisper.cpp) (MIT) com os pesos do Whisper da OpenAI (MIT); [ONNX Runtime](https://github.com/microsoft/onnxruntime) (MIT) com [Dawn](https://dawn.googlesource.com/dawn) para a placa gráfica (BSD-3-Clause, incluído na versão para computador); o modelo de voz MDX-Net do [Ultimate Vocal Remover](https://github.com/Anjok07/ultimatevocalremovergui) (MIT); [yt-dlp](https://github.com/yt-dlp/yt-dlp) (Unlicense); [Deno](https://github.com/denoland/deno) (MIT); [spotDL](https://github.com/spotDL/spotify-downloader) (MIT); [FFmpeg](https://ffmpeg.org) (GPL/LGPL, usado como programa separado).
- As cópias de outras apps são lidas com [SQLite](https://sqlite.org) (domínio público) através de [rusqlite](https://github.com/rusqlite/rusqlite) (MIT).
- Tipo de letra [Inter](https://github.com/rsms/inter), de The Inter Project Authors, sob a SIL Open Font License 1.1 (`assets/fonts/Inter-LICENSE.txt`).
