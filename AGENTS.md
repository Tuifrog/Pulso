# Publicação do Pulso

Ao preparar uma nova versão, siga o padrão solicitado pelo mantenedor. Escreva em português do Brasil. Publique somente quando a publicação tiver sido solicitada.

1. Confira a última release pública em Tuifrog/Pulso e o estado da branch principal. Compare todas as mudanças desde a última versão publicada, incluindo versões intermediárias locais.
2. Sincronize a versão no Cargo.toml e no Cargo.lock. Confira a versão da janela e do executável. Execute formatação, Clippy, compilação release e testes com mídia sintética. Para mudanças de desempenho, compare a versão anterior com a nova em janela visível, com e sem legenda, e registre metodologia, variações e falhas.
3. Atualize o README com o que o player faz, para quais PCs foi pensado, Windows e arquitetura suportados, formatos, limites, primeiros passos, links de download e novidades. Não invente requisitos de hardware nem generalize medições locais.
4. Capture a interface da versão real com uma biblioteca de demonstração isolada. Salve as imagens em docs/imagens/<versão>/, revise os dados visíveis e use texto alternativo. Mostre cada mudança visível. Para melhorias internas, explique o efeito e use gráficos ou resultados verificáveis quando disponíveis. Mantenha docs/GUIA.md atualizado.
5. Escreva as notas em docs/releases/v<versão>.md e use-as na aba Releases. Liste novidades, correções, desempenho, limitações, instruções de atualização e arquivos para download.
6. Confira se o commit contém código, documentação e imagens, sem dados pessoais, credenciais ou binários de compilação. Use uma tag v<versão> no commit exato e preserve o histórico.
7. Monte uma release em rascunho com Pulso.exe, pacote portátil Windows x64, código-fonte e somas SHA-256. Confira os anexos antes de publicar. Após publicar, valide a tag, os links do README, a versão mais recente e a integridade dos downloads.
