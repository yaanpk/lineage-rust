# Suporte ao Classic (L2JMobius Classic 3.5, protocolo 286/306)

Esta branch (`classic-286`) ensina o cliente a falar com um servidor L2JMobius Classic 3.5
usando um cliente Classic (por exemplo o Lucera2 Legacy).

## O que já funciona

- **Detecção automática**: se a pasta `system/` do cliente tem as tabelas `_Classic`
  (`Skillgrp_Classic.dat`, `Npcgrp_Classic.dat`...), o jogo usa o lobby Classic com o
  protocolo 286.
- **Login**: lista de servidores no formato do LoginServer Classic.
- **Game server**: `VersionCheck` de 26 bytes, lista de personagens, `CharSelected` e
  `EnterWorld` com os campos exatos do `GameServer.jar`.

Os pacotes do mundo (UserInfo, NpcInfo, inventário...) ainda são os do High Five e são o
próximo passo.

## Forçar o protocolo

A variável `KILLER_PROTOCOL` muda a detecção:

- `KILLER_PROTOCOL=306`: usa o Classic com o protocolo 306
- `KILLER_PROTOCOL=273`: volta para o High Five

## Android

1. Copie a pasta do cliente para o celular em
   `Android/data/dev.killer.client/files/L2Killer/`, com as pastas `system`, `maps`,
   `textures`, `animations`, `staticmeshes` e `systextures`.
   No Lucera2 Legacy, a pasta `system_en` precisa ser copiada com o nome `system`.
2. No PC, o servidor já escuta em todas as interfaces (`0.0.0.0`), e o
   `default-ipconfig.xml` do L2JMobius manda o IP da rede local para quem conecta pela
   rede de casa. Basta liberar as portas TCP 2106 e 7777 no firewall do Windows.
3. Na tela de login do app, toque na engrenagem e coloque o IP do PC e a porta 2106.

O APK é gerado pela aba **Actions** do GitHub, no workflow **android**, a cada envio para
esta branch.
