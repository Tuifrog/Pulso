# Pulso 1.3.2

**Player portátil de músicas e vídeos para Windows 10 e 11 de 64 bits (x64).** Abra seus arquivos locais, organize álbuns e favoritos e continue um vídeo de onde parou. O Pulso funciona offline, sem instalador e sem cadastro.

**[Baixar Pulso.exe · Windows x64](https://github.com/Tuifrog/Pulso/releases/download/v1.3.2/Pulso.exe)** · [Pacote portátil ZIP](https://github.com/Tuifrog/Pulso/releases/download/v1.3.2/Pulso-1.3.2-Windows-x64.zip) · [Notas da versão](https://github.com/Tuifrog/Pulso/releases/tag/v1.3.2) · [Guia completo](docs/GUIA.md)

## Novidades da versão 1.3.2

- **WebM com VP8, VP9 e Vorbis.** O executável inclui os decodificadores para VP8 e VP9 de 8 bits em 4:2:0 com dimensões pares e para Vorbis mono ou estéreo. O áudio Opus continua usando o Windows. A reprodução desses vídeos usa CPU e pode exigir mais processamento em resoluções altas.
- **Vídeos com extensão trocada.** Um MKV salvo como `.mp4` podia falhar com o erro `0xC00D36C4`. Se o leitor associado à extensão rejeitar o conteúdo, o Pulso tenta os demais leitores do Windows. O arquivo original permanece intacto.

![Biblioteca de demonstração do Pulso 1.3.2 na aba Vídeos](docs/imagens/1.3.2/videos.png)

## Mini player da versão 1.3.1

Ao minimizar, o Pulso sai da barra de tarefas e a música continua tocando. Passe o mouse sobre o ícone do Pulso junto ao relógio ou no menu **Mostrar ícones ocultos**. O painel exibe a capa, o nome da música, o tempo restante e o progresso. A posição do ícone segue as preferências do Windows.

| Durante a reprodução | Em pausa |
| --- | --- |
| ![Controle compacto com capa, título, tempo restante e botão de pausa](docs/imagens/1.3.1/compact-playing.png) | ![Controle compacto com botão para retomar a música](docs/imagens/1.3.1/compact-paused.png) |

Clique no botão redondo para pausar ou continuar. Clique na capa ou no ícone para restaurar a janela. Use o botão direito no ícone para abrir o player, pausar, continuar ou sair. Quando o ponteiro se afasta, o painel desaparece. O **X** da janela principal encerra o programa.

## Consumo de CPU e RAM em segundo plano

![CPU e memória médias nas três condições de reprodução minimizada](docs/imagens/1.3.0/consumo.svg)

| Cenário com a janela minimizada | CPU média | RAM média | Pico de RAM observado |
| --- | ---: | ---: | ---: |
| 1.2.1 na barra de tarefas | 0,38% | 25,15 MiB | 25,27 MiB |
| 1.3.0 com o mini player oculto | 0,40% | 25,54 MiB | 25,62 MiB |
| 1.3.0 com o mini player visível | 0,61% | 29,26 MiB | 29,29 MiB |

Com o painel oculto, a 1.3.0 usou em média **0,39 MiB a mais** que a 1.2.1. Na 1.3.0, deixar o painel visível acrescentou **3,72 MiB e 0,20 ponto percentual de CPU** em média. As diferenças foram calculadas antes do arredondamento.

<details>
<summary>Como medimos e onde consultar os dados</summary>

Foram nove execuções em um PC com quatro processadores lógicos, três por cenário em ordem alternada. Usamos o mesmo MP3 com capa incorporada, volume zero e bibliotecas isoladas. Em cada execução, coletamos 40 amostras durante cerca de dez segundos e confirmamos a passagem automática à faixa seguinte.

O teste simulou o aviso de passagem do mouse do Windows e verificou a visibilidade real do painel. A CPU é a parcela da capacidade total do PC usada pelo processo. A RAM é a memória residente. O pico é a maior amostra observada. Os resultados variam conforme o computador e a mídia.

[Dados das nove execuções em CSV](docs/desempenho-1.3.0.csv)

</details>

## Biblioteca

![Pulso 1.2.1 com a aba Músicas, capa, favoritos e controles de reprodução](docs/imagens/1.2.1/musicas.jpg)

## Para qual PC foi feito?

O Pulso foi pensado para notebooks e desktops de uso diário, inclusive máquinas mais modestas com vídeo integrado. A interface é nativa do Windows e o player usa o Media Foundation para aproveitar a aceleração de vídeo quando o hardware, o driver e o codec permitem.

Para ouvir músicas e assistir a vídeos locais, basta o executável e o suporte do Windows aos formatos usados. Não é preciso instalar Rust, Python ou FFmpeg. Se o Windows indicar ausência de VCRUNTIME140.dll, instale o [Microsoft Visual C++ Redistributable x64](https://aka.ms/vs/17/release/vc_redist.x64.exe). A reprodução de HEVC, DTS, TrueHD e outros formatos depende dos componentes disponíveis. Não foram definidos requisitos mínimos de RAM ou CPU, nem validada a reprodução em 4K.

## Primeiros passos

1. Baixe e abra **Pulso.exe**. Se já usa o Pulso, feche a versão anterior antes de trocar o arquivo. O executável não tem assinatura digital.
2. Clique em **Adicionar** ou **Pasta**, ou arraste arquivos para a janela. Use as abas **Músicas** e **Vídeos** para navegar pela coleção.
3. Marque o coração para guardar favoritos. Busque por arquivo, artista, álbum ou pasta. Pressione **F1** para consultar os atalhos.

## Vídeos, legendas e áudio

![Vídeo de demonstração com legenda em português, miniaturas e barra de progresso do Pulso](docs/imagens/1.2.1/legendas.jpg)

Coloque `Filme.srt` ou `Filme.vtt` na pasta de `Filme.mp4` para carregar a legenda automaticamente. Use arquivos UTF-8 de até 4 MiB. Para trocar de idioma, pressione **A** e escolha uma das faixas reconhecidas pelo Windows.

| Menu de três pontos | Seleção de áudio |
| --- | --- |
| ![Menu com opções de áudio, legenda, lista, Blu-ray e atualização de capas](docs/imagens/1.2.1/menu.jpg) | ![Seletor de áudio com faixas em inglês e português](docs/imagens/1.2.1/audio.jpg) |
| **Ctrl + L** abre outra legenda. **L** mostra ou oculta o texto. | **A** troca a faixa mantendo a posição e o estado de pausa. |

A imagem de abertura mostra a biblioteca da 1.3.2. As imagens do mini player são da versão 1.3.1 e as demais capturas são da 1.2.1. Todas usam mídia de demonstração.

## O que ele reproduz

| Conteúdo | Recursos |
| --- | --- |
| Música | MP3, WAV, FLAC, M4A, AAC e WMA. Leitura de tags e capas incorporadas em MP3, além das capas externas. |
| Vídeo | MP4, MKV, MOV, M4V, AVI, WMV, WebM, TS e M2TS, entre outros. Miniaturas, tela cheia e retomada da posição. |
| Listas | Importação de M3U e M3U8 locais em UTF-8 e exportação da lista visível em M3U8. |
| Blu-ray sem proteção | Leitura de pasta BDMV, playlists MPLS e segmentos M2TS. Sem menus BD-J, montagem de ISO ou reprodução de discos protegidos. |

## Recursos introduzidos nas versões 1.2.0 e 1.2.1

- **Reprodução** com cinco novos formatos de música, escolha da faixa de áudio e legendas externas SRT e WebVTT.
- **Biblioteca protegida** com cópia da versão anterior em `biblioteca.bak`, detecção de alterações externas e modo somente leitura quando outra janela está gravando ou a leitura falha.
- **Miniaturas** com novas tentativas em segundo plano quando o Windows não entrega a imagem na primeira solicitação.
- **Menos trabalho para a CPU** com atualizações parciais da barra e das legendas, reutilização de fontes e de um pequeno buffer gráfico e agrupamento de avisos do motor de reprodução.

A biblioteca e as preferências ficam em `%LOCALAPPDATA%\Pulso`. Consulte o [guia de recuperação](docs/GUIA.md#proteção-e-recuperação) antes de restaurar uma cópia.

<details>
<summary>Histórico de desempenho em vídeo Full HD nas versões 1.2.0 e 1.2.1</summary>


![Comparação de uso de CPU nas versões 1.2.0 e 1.2.1 com e sem legenda](docs/imagens/1.2.1/cpu.svg)

| Cenário | CPU 1.2.0 | CPU 1.2.1 | RAM 1.2.0 | RAM 1.2.1 |
| --- | ---: | ---: | ---: | ---: |
| Sem legenda | 4,50% | **3,60%** | 157,95 MiB | 158,12 MiB |
| Com legenda SRT | 8,18% | **3,48%** | 159,49 MiB | 159,30 MiB |

Na máquina de teste, a CPU média caiu **57,4% com legendas** e **20,1% sem legendas** em relação à 1.2.0. A diferença média de memória ficou abaixo de 0,2 MiB nos dois cenários.

Foram 16 medições válidas de aproximadamente oito segundos, em ordem alternada, com o mesmo vídeo sintético H.264 de 1920 × 1080 a 30 fps, janela visível e áudio silenciado. A CPU corresponde à parcela da capacidade total dos quatro processadores lógicos e a RAM à memória residente do processo. Uma rodada foi refeita após uma janela exceder quatro segundos para fechar. A causa não foi confirmada. Os resultados variam conforme o PC e o arquivo.

[Dados das 16 execuções](docs/desempenho-1.2.1.csv)

</details>

 [Atalhos](docs/GUIA.md#controles) · [Compilação e testes](docs/GUIA.md#compilação-e-verificação) · [Licenças de terceiros](NOTICE)
