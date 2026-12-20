# Pulso

Player portátil para Windows 10 e 11 x64, escrito em Rust. Reproduz música e vídeo locais e organiza a biblioteca por nome, data de modificação ou álbum.

**[Baixar Pulso.exe](https://github.com/Tuifrog/Pulso/releases/latest/download/Pulso.exe)** · [Versões e código-fonte](https://github.com/Tuifrog/Pulso/releases)

## Como começar

1. Baixe o executável e abra o Pulso. A versão aparece na barra de título.
2. Use **Adicionar** ou **Pasta**, ou arraste arquivos para a janela.
3. Pressione **F1** para consultar os atalhos.

Antes de atualizar, feche a versão anterior. A biblioteca é mantida ao trocar de executável. A versão distribuída não tem assinatura digital.

## Biblioteca

- Use **Adicionar**, **Pasta** ou arraste arquivos e pastas. A busca inclui nome do arquivo, artista, álbum e pasta.
- O seletor ao lado do total de músicas ou vídeos alterna entre ordem de adição, data de modificação nas duas direções, nome em ordem natural crescente ou decrescente e álbuns. Cada aba lembra sua própria escolha.
- Em **Álbuns**, o Pulso lê o álbum do MP3, seguido de número de disco, faixa e nome. Quando a tag falta, o nome da pasta identifica o álbum. Vídeos usam a pasta. Para exibir um álbum, clique com o botão direito na faixa e escolha **Mostrar só este álbum ou pasta**. Clique no X da busca ou use Esc para voltar.
- O coração marca favoritos. O menu de três pontos permite atualizar dados e capas, abrir pastas Blu-ray, ordenar, salvar uma lista M3U8 ou limpar a categoria. A remoção de itens preserva os arquivos no disco.
- A lista de reprodução aceita arquivos locais M3U e M3U8 em UTF-8. Exportações usam caminhos absolutos.
- A biblioteca e as preferências ficam em %LOCALAPPDATA%\Pulso\biblioteca.dat. A posição é salva para vídeos a mais de três segundos do começo e do fim. Parar zera a posição. Arquivos de biblioteca antigos são aceitos.

## Capas

O player procura a arte incorporada no MP3, uma imagem de mesmo nome ao lado do arquivo (por exemplo, Filme.jpg para Filme.mkv) e as imagens cover.jpg, folder.jpg, poster.jpg, cover.png, folder.png ou poster.png da pasta. Para vídeos sem imagem externa, solicita uma miniatura ao Windows. Na falta de miniatura ou capa válida, usa a ilustração padrão. Para substituir a capa, adicione a imagem local e use **Atualizar capas e dados**. Capas MP3 embutidas de até 8 MiB e imagens com até 36 megapixels e no máximo 12.000 pixels por eixo são aceitas.

A extração roda fora da interface. Há um trabalho de imagem por vez. O cache guarda até 40 miniaturas com lado máximo de 80 pixels e uma capa principal de até 480 pixels. Isso limita os pixels retidos a 1.945.600 bytes (1,86 MiB). Buffers transitórios do decodificador, imagens de tela, ilustração padrão, metadados e cache do Windows têm custos separados. O vídeo é enviado diretamente ao renderizador do Windows.

## Vídeo e Blu-ray

- Testados com amostras locais no Windows disponível durante o desenvolvimento: MP3, MP4 H.264 com e sem áudio, MKV, MOV, M4V, AVI, WMV, WebM, TS, M2TS e uma estrutura BDMV de teste.
- Também é possível escolher ASF, MPG, MPEG, M2V, 3GP, 3G2, MTS e VOB. A reprodução desses arquivos e dos fluxos de áudio depende dos codecs disponíveis. A extensão sozinha não garante compatibilidade.
- Para conteúdo Blu-ray sem proteção, escolha **… → Abrir pasta Blu-ray** e selecione a raiz do disco montado ou BDMV. O player escolhe a playlist MPLS válida de maior duração. Se não houver playlist válida, tenta o maior arquivo M2TS em STREAM. Para escolher outro título, abra o arquivo MPLS diretamente. Para um clipe isolado, abra o M2TS.
- As playlists são reproduzidas um segmento por vez. A linha de tempo soma os segmentos. Pode ocorrer uma pausa curta entre eles. O player usa o ângulo principal. Os pontos de corte usam CLPI quando disponível. Sem esses dados é possível haver diferença no ponto de entrada. Não há menus BD-J, reprodução de mídia protegida, montagem interna de ISO, seleção de legendas ou escolha manual de áudio. Nenhum leitor óptico físico foi testado.
- O motor usa Media Foundation, com aceleração por hardware conforme o driver e o codec. O caminho AC-3 usa um transformador local em Rust e saída estéreo PCM. E-AC-3 básico depende do fluxo. DTS, TrueHD, HEVC e outros formatos podem requerer componentes adicionais ou não funcionar. A ausência de uma faixa reconhecida pelo Windows pode resultar em vídeo sem som.

## Controles

| Tecla | Ação |
| --- | --- |
| Espaço ou clique no vídeo | Tocar ou pausar |
| ← / → | Voltar ou avançar cinco segundos |
| Ctrl + ← / → | Faixa anterior ou próxima |
| ↑ / ↓ ou roda do mouse | Alterar volume |
| M | Mudo |
| S / R | Aleatório ou repetição |
| F, F11 ou duplo clique no vídeo | Alternar tela cheia |
| Esc | Sair da tela cheia ou limpar a busca e o filtro |
| Ctrl + O / Ctrl + P | Arquivos ou pasta |
| Ctrl + F / Enter | Buscar ou tocar primeiro resultado |
| F1 | Ajuda |

## Compilação e verificação

Use Rust para x86_64-pc-windows-msvc, ferramentas C++ do Visual Studio e Windows SDK. A versão de desenvolvimento foi compilada com rustc 1.100.1. O build.rs gera o ícone, a versão do recurso e incorpora o NOTICE. O programa dispensa FFmpeg e Python para reprodução.

```powershell
cargo build --release --locked
cargo test --release --locked
cargo clippy --tests --locked -- -D warnings
```

O executável sai em target\release\pulso.exe. Para os testes que precisam de mídia, execute .\Test-Pulso.ps1 na raiz do projeto em uma sessão interativa do Windows. O script gera amostras sintéticas em target\samples com FFmpeg e Python 3, configura PULSO_SAMPLES e inclui os testes marcados como ignorados. Use uma pasta de amostras nova e um volume que aceite hard links. O arquivo Test-Pulso.ps1 também aceita o caminho de FFmpeg em -Ffmpeg.

A verificação local incluiu 23 testes. As amostras de vídeo são sintéticas. O teste de AC-3 usa um tom de 440 Hz e verifica a presença de PCM. O teste da biblioteca percorre 312 caminhos de mídia com a mesma capa de teste. Os testes não substituem a avaliação subjetiva de qualidade nem verificam todos os codecs possíveis.
