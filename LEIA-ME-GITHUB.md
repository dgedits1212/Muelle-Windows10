# Compilação do Muelle no GitHub Actions

Este pacote contém o código-fonte original do Muelle 0.1.26 e um workflow para compilar o executável Windows x64 automaticamente.

## O que mudou: vidro no Windows 10

O Windows 10 não tem o "host backdrop brush" que o Muelle usa no Windows 11, por isso o dock era desenhado sólido. Agora, no Windows 10 (build 17134 ou mais recente), o dock usa o **acrílico nativo do DWM**:

- Uma janela auxiliar (`apps/dock/src/acrylic.rs`) fica logo abaixo da janela visual do dock e desfoca o que está atrás dela. Ela é recortada, a cada quadro, no formato da pílula do dock e acompanha a magnificação, o arrastar e o auto-ocultar.
- Por cima, o dock desenha a mesma tinta, o brilho de lente (Liquid Glass), o reflexo e a borda que já desenhava no Windows 11.
- Só o dock vira vidro. Menus, pré-visualizações, pastas e a barra superior continuam sólidos no Windows 10.
- Se "Efeitos de transparência" estiver desligado no Windows ou a economia de energia estiver ligada, o dock volta a ser sólido, como antes.
- No Windows 11 nada muda.

Variável de ambiente para testar (opcional): `MUELLE_W10_GLASS=blur` usa o desfoque mais leve do Windows 10, e `MUELLE_W10_GLASS=off` desliga o efeito.

**Atenção:** esta alteração não foi compilada nem testada em um Windows 10 real. Compile pelo GitHub Actions e teste antes de substituir sua instalação.

## Envio para o repositório

1. Instale o GitHub Desktop: https://desktop.github.com/
2. No GitHub Desktop, entre na sua conta.
3. Use **File → Clone repository**, selecione `dgedits1212/Muelle-Windows10` e escolha uma pasta local.
4. Extraia o conteúdo deste ZIP e copie todo o conteúdo da pasta `Muelle-0.1.26` para a pasta clonada (incluindo arquivos e pastas ocultas como `.github`).
5. Se o Windows perguntar, mescle as pastas e substitua apenas arquivos iguais.
6. No GitHub Desktop, escreva a mensagem `Add Muelle source and Windows build workflow` e clique em **Commit to main**.
7. Clique em **Push origin**.

## Baixar o resultado

No repositório do GitHub, abra **Actions** → **Build Muelle for Windows**. Quando a execução terminar com marca verde, abra a execução e baixe o artefato `muelle-windows-x64`.
