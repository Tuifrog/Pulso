# Guia do Pulso 1.3.2

Player portátil para Windows 10 e 11 x64, escrito em Rust. Reproduz música e vídeo locais e organiza a biblioteca por nome, data de modificação ou álbum.

[Versões publicadas no GitHub](https://github.com/Tuifrog/Pulso/releases) · [Código-fonte](https://github.com/Tuifrog/Pulso)

## Ouvir com a janela minimizada

Minimize o Pulso para retirar a janela da barra de tarefas. A música continua tocando. Procure o ícone do Pulso na área de notificação, perto do relógio ou dentro do menu **Mostrar ícones ocultos**. O Windows controla essa posição.

- Passe o ponteiro sobre o ícone para ver o mini player quadrado. A capa preenche o painel, com recorte central para imagens retangulares. Se a faixa não tiver capa, o Pulso exibe sua ilustração padrão. O nome da faixa, a barra de progresso e o tempo restante aparecem sobre a imagem. Enquanto a duração for desconhecida, o contador mostra `--:--`.
- Leve o ponteiro até o painel e clique no botão redondo para pausar ou continuar. O painel desaparece pouco depois de o ponteiro sair dele e do ícone.
- Clique no ícone, na capa ou no título para voltar à janela principal. O botão direito no ícone oferece **Abrir Pulso**, **Pausar** ou **Continuar** e **Sair**.
- O **X** da janela principal encerra o programa. Se a área de notificação estiver indisponível, o Pulso mantém a minimização normal na barra de tarefas.

## Desempenho na versão 1.2.1

Durante a reprodução, a janela atualiza o marcador quando ele muda de posição na tela, o tempo quando muda o segundo e a faixa de legendas quando muda o texto. Redimensionar a janela, exibir controles ou trocar a legenda ainda pode exigir um redesenho completo. A atualização do relógio de mídia continua com o intervalo de 95 ms da versão 1.2.0.

A interface reutiliza as fontes e um buffer de 256 × 64 pixels para pequenos desenhos. Quando vários eventos do motor chegam juntos, um único aviso pode levar a janela a processar todos eles. A versão 1.2.1 mantém os formatos de mídia e de biblioteca da versão 1.2.0.

## Como começar

1. Abra o arquivo **Pulso.exe**. A versão aparece na barra de título.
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

### Proteção e recuperação

A primeira janela com acesso à gravação mantém um bloqueio em `biblioteca.lock`. As demais abrem em **Somente leitura**. Nelas você pode reproduzir mídia e exportar uma lista, mas as mudanças locais serão descartadas ao fechar. Reabra o programa depois de fechar a primeira janela para voltar a salvar.

Antes de substituir a biblioteca, o Pulso confere se o conteúdo em disco mudou e guarda a versão anterior em `biblioteca.bak`. Falha de leitura ou formato inválido bloqueiam a gravação. Para recuperar uma cópia, feche todas as janelas, abra `%LOCALAPPDATA%\Pulso`, preserve o arquivo atual com outro nome e copie `biblioteca.bak` para `biblioteca.dat` se o backup existir. Reabra o programa e confira a lista.

## Áudio e legendas

- A aba de músicas aceita MP3, WAV, FLAC, M4A, AAC e WMA. O Windows fornece os decodificadores para os novos formatos. As tags e a arte incorporada são lidas de MP3.
- Com a mídia aberta, pressione **A** ou use **… → Faixa de áudio**. O menu mostra as faixas reconhecidas e o idioma quando informado pelo Windows. A troca reabre a mídia na posição atual e mantém a pausa. Pode haver uma breve interrupção. Em playlists Blu-ray, o Pulso tenta manter o número da faixa entre segmentos.
- Para carregar legendas automaticamente, coloque `Filme.srt` ou `Filme.vtt` junto de `Filme.mkv`. O SRT tem preferência. Use **Ctrl + L** para escolher outro arquivo e **L** para ocultar ou mostrar o texto. As mesmas opções estão no menu de três pontos.
- As legendas são externas, em UTF-8, com até 4 MiB. O texto aparece numa faixa abaixo do vídeo, também em tela cheia. A reprodução usa texto simples, sem estilos ou posicionamento WebVTT. Em intervalos sobrepostos, prevalece a entrada mais recente.

## Capas

O player procura a arte incorporada no MP3, uma imagem de mesmo nome ao lado do arquivo (por exemplo, Filme.jpg para Filme.mkv) e as imagens cover.jpg, folder.jpg, poster.jpg, cover.png, folder.png ou poster.png da pasta. Para vídeos sem imagem externa, solicita uma miniatura ao Windows e repete o pedido até três vezes em caso de falha. Na falta de miniatura ou capa válida, usa a ilustração padrão. Para substituir a capa, adicione a imagem local e use **Atualizar capas e dados**. Capas MP3 embutidas de até 8 MiB e imagens com até 36 megapixels e no máximo 12.000 pixels por eixo são aceitas.

A extração roda fora da interface. Há um trabalho de imagem por vez. O cache guarda até 40 miniaturas com lado máximo de 80 pixels e uma capa principal de até 480 pixels. Isso limita os pixels retidos a 1.945.600 bytes (1,86 MiB). Buffers transitórios do decodificador, imagens de tela, ilustração padrão, metadados e cache do Windows têm custos separados. O vídeo é enviado diretamente ao renderizador do Windows.

## WebM

Adicione o arquivo na aba **Vídeos**. O Pulso inclui libvpx para VP8 e VP9 de 8 bits em 4:2:0 com dimensões pares e libvorbis para Vorbis mono ou estéreo. A saída de áudio Vorbis é estéreo. O áudio Opus usa o decodificador do Windows. A biblioteca de vídeos e os controles de pausa e busca são os mesmos dos outros formatos.

A decodificação integrada de vídeo usa CPU. Arquivos grandes ou com alta taxa de quadros podem exigir mais processamento. A imagem em miniatura depende do Windows. Perfis de 10 ou 12 bits, HDR, mudanças de resolução durante a reprodução e Vorbis multicanal não foram validados.

## Vídeo e Blu-ray

Se um MKV estiver salvo como `.mp4`, abra o item normalmente. A partir da versão 1.3.2, quando o leitor escolhido pela extensão falha, o Pulso pede ao Media Foundation que tente os demais leitores registrados. Esse processo dispensa conversão e preserva o arquivo. A biblioteca continua filtrando as extensões aceitas. Um arquivo incompleto ou sem decodificador disponível ainda pode falhar.

- Testados com amostras locais no Windows disponível durante o desenvolvimento: MP3, MP4 H.264 com e sem áudio, MKV, MOV, M4V, AVI, WMV, WebM, TS, M2TS e uma estrutura BDMV de teste.
- Também é possível escolher ASF, MPG, MPEG, M2V, 3GP, 3G2, MTS e VOB. A reprodução desses arquivos e dos fluxos de áudio depende dos codecs disponíveis. A extensão sozinha não garante compatibilidade.
- Para conteúdo Blu-ray sem proteção, escolha **… → Abrir pasta Blu-ray** e selecione a raiz do disco montado ou BDMV. O player escolhe a playlist MPLS válida de maior duração. Se não houver playlist válida, tenta o maior arquivo M2TS em STREAM. Para escolher outro título, abra o arquivo MPLS diretamente. Para um clipe isolado, abra o M2TS.
- As playlists são reproduzidas um segmento por vez. A linha de tempo soma os segmentos. Pode ocorrer uma pausa curta entre eles. O player usa o ângulo principal. Os pontos de corte usam CLPI quando disponível. Sem esses dados é possível haver diferença no ponto de entrada. Não há menus BD-J, reprodução de mídia protegida, montagem interna de ISO ou leitura de legendas embutidas. Nenhum leitor óptico físico foi testado.
- O motor usa Media Foundation, com aceleração por hardware conforme o driver e o codec. O caminho AC-3 usa um transformador local em Rust e saída estéreo PCM. E-AC-3 básico depende do fluxo. DTS, TrueHD, HEVC e outros formatos podem requerer componentes adicionais ou não funcionar. A ausência de uma faixa reconhecida pelo Windows pode resultar em vídeo sem som.

## Controles

| Tecla | Ação |
| --- | --- |
| Espaço ou clique no vídeo | Tocar ou pausar |
| ← / → | Voltar ou avançar cinco segundos |
| Ctrl + ← / → | Faixa anterior ou próxima |
| ↑ / ↓ ou roda do mouse | Alterar volume |
| M | Mudo |
| A | Escolher faixa de áudio |
| Ctrl + L | Abrir legenda externa |
| L | Mostrar ou ocultar legenda |
| S / R | Aleatório ou repetição |
| F, F11 ou duplo clique no vídeo | Alternar tela cheia |
| Esc | Sair da tela cheia ou limpar a busca e o filtro |
| Ctrl + O / Ctrl + P | Arquivos ou pasta |
| Ctrl + F / Enter | Buscar ou tocar primeiro resultado |
| F1 | Ajuda |

## Compilação e verificação

Use Rust para x86_64-pc-windows-msvc, ferramentas C++ do Visual Studio e Windows SDK. A versão de desenvolvimento foi compilada com rustc 1.100.1. O build.rs gera o ícone, a versão do recurso e incorpora o NOTICE. O executável dispensa FFmpeg, Python e instalação de pacotes de codecs para as faixas WebM tratadas internamente.

Instale o [vcpkg](https://github.com/microsoft/vcpkg) e deixe o comando `vcpkg` no PATH. Abra o PowerShell na raiz do projeto em um caminho curto. O manifesto fixa a versão das bibliotecas estáticas. A variável opcional `PULSO_VCPKG` pode indicar outro diretório do triplet com as pastas `lib` e `include`.

```powershell
vcpkg install --triplet x64-windows-static-md --x-install-root=target/vcpkg_installed
cargo build --release --locked
cargo test --release --locked
cargo clippy --all-targets --locked -- -D warnings
```

O executável sai em target\release\pulso.exe. Para os testes que precisam de mídia, execute .\Test-Pulso.ps1 na raiz do projeto em uma sessão interativa do Windows. O script gera amostras sintéticas em uma nova pasta `target\samples-…` com FFmpeg e Python 3, configura PULSO_SAMPLES e inclui os testes marcados como ignorados. Use um volume que aceite hard links. O script aceita os caminhos dos programas em `-Ffmpeg` e `-Python`. Use `-GenerateOnly` para gerar as amostras e configurar a variável de ambiente sem executar os testes.

O teste `webm_playback` confere os quadros VP8 e VP9, os dados PCM do Vorbis, a seleção de áudio e os controles de reprodução. A bateria inclui o teste `mislabeled_video`, que abre amostras sintéticas com extensões trocadas, pausa, busca perto do fim, retoma a reprodução e confere os bytes dos arquivos. Os testes do painel compacto verificam a posição e o contraste em diferentes escalas, a contagem regressiva, minimização, pausa, retomada e restauração da janela. O teste integrado exige o Explorer e simula as notificações de mouse do Windows. A bateria inclui também testes de proteção da biblioteca, troca entre duas faixas AAC em MP4, legendas, miniaturas e reprodução dos cinco novos formatos de áudio. As amostras de vídeo são sintéticas. O teste da janela compara os pixels de atualizações parciais da barra com um redesenho completo, inclusive ao voltar no tempo. O teste de AC-3 usa um tom de 440 Hz e verifica a presença de PCM. O teste da biblioteca percorre 312 caminhos de mídia com a mesma capa de teste. Os testes não substituem a avaliação subjetiva de qualidade nem verificam todos os codecs possíveis.
