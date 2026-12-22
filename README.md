# Pulso 1.2.1

**Player portátil de músicas e vídeos para Windows 10 e 11 de 64 bits (x64).** Abra seus arquivos locais, organize álbuns e favoritos e continue um vídeo de onde parou. O Pulso funciona offline, sem instalador e sem cadastro.

**[Baixar Pulso.exe · 609 KiB](https://github.com/Tuifrog/Pulso/releases/download/v1.2.1/Pulso.exe)** · [Pacote portátil ZIP](https://github.com/Tuifrog/Pulso/releases/download/v1.2.1/Pulso-1.2.1-Windows-x64.zip) · [Notas da versão](https://github.com/Tuifrog/Pulso/releases/tag/v1.2.1) · [Guia completo](docs/GUIA.md)

![Pulso 1.2.1 com a aba Músicas, capa, favoritos e controles de reprodução](docs/imagens/1.2.1/musicas.jpg)

## Para qual PC foi feito?

O Pulso foi pensado para notebooks e desktops de uso diário, inclusive máquinas mais modestas com vídeo integrado. A interface é nativa do Windows e o player usa o Media Foundation para aproveitar a aceleração de vídeo quando o hardware, o driver e o codec permitem.

Para ouvir músicas e assistir a vídeos locais, basta o executável e o suporte do Windows aos formatos usados. Não é preciso instalar Rust, Python ou FFmpeg. A reprodução de HEVC, DTS, TrueHD e outros formatos depende dos componentes disponíveis. Não foram definidos requisitos mínimos de RAM ou CPU, nem validada a reprodução em 4K.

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

As capturas mostram o Pulso 1.2.1 com uma biblioteca de demonstração e mídia sintética.

## O que ele reproduz

| Conteúdo | Recursos |
| --- | --- |
| Música | MP3, WAV, FLAC, M4A, AAC e WMA. Leitura de tags e capas incorporadas em MP3, além das capas externas. |
| Vídeo | MP4, MKV, MOV, M4V, AVI, WMV, WebM, TS e M2TS, entre outros. Miniaturas, tela cheia e retomada da posição. |
| Listas | Importação de M3U e M3U8 locais em UTF-8 e exportação da lista visível em M3U8. |
| Blu-ray sem proteção | Leitura de pasta BDMV, playlists MPLS e segmentos M2TS. Sem menus BD-J, montagem de ISO ou reprodução de discos protegidos. |

## O que mudou desde a 1.1.0

- **Reprodução** com cinco novos formatos de música, escolha da faixa de áudio e legendas externas SRT e WebVTT.
- **Biblioteca protegida** com cópia da versão anterior em `biblioteca.bak`, detecção de alterações externas e modo somente leitura quando outra janela está gravando ou a leitura falha.
- **Miniaturas** com novas tentativas em segundo plano quando o Windows não entrega a imagem na primeira solicitação.
- **Menos trabalho para a CPU** com atualizações parciais da barra e das legendas, reutilização de fontes e de um pequeno buffer gráfico e agrupamento de avisos do motor de reprodução.

A biblioteca e as preferências ficam em `%LOCALAPPDATA%\Pulso`. Consulte o [guia de recuperação](docs/GUIA.md#proteção-e-recuperação) antes de restaurar uma cópia.

## Desempenho medido

![Comparação de uso de CPU nas versões 1.2.0 e 1.2.1 com e sem legenda](docs/imagens/1.2.1/cpu.svg)

| Cenário | CPU 1.2.0 | CPU 1.2.1 | RAM 1.2.0 | RAM 1.2.1 |
| --- | ---: | ---: | ---: | ---: |
| Sem legenda | 4,50% | **3,60%** | 157,95 MiB | 158,12 MiB |
| Com legenda SRT | 8,18% | **3,48%** | 159,49 MiB | 159,30 MiB |

Na máquina de teste, a CPU média caiu **57,4% com legendas** e **20,1% sem legendas** em relação à 1.2.0. A diferença média de memória ficou abaixo de 0,2 MiB nos dois cenários.

Foram 16 medições válidas de aproximadamente oito segundos, em ordem alternada, com o mesmo vídeo sintético H.264 de 1920 × 1080 a 30 fps, janela visível e áudio silenciado. A CPU corresponde à parcela da capacidade total dos quatro processadores lógicos e a RAM à memória residente do processo. Uma rodada foi refeita após uma janela exceder quatro segundos para fechar. A causa não foi confirmada. Os resultados variam conforme o PC e o arquivo.

[Dados das 16 execuções](docs/desempenho-1.2.1.csv) · [Atalhos](docs/GUIA.md#controles) · [Compilação e testes](docs/GUIA.md#compilação-e-verificação) · [Licenças de terceiros](NOTICE)
