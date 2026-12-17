# CashVault — Unreleased

---

# CashVault — v0.4.0

## Features
- **Feature:** card "Lucro do mês" não mostra mais a variação percentual de cada mês anterior — só o mês e o lucro. A % de lucro não fazia sentido quando o mês anterior tinha lucro perto de zero ou negativo. A % do "Saldo em caixa" continua.
- **Feature:** card "Variação mensal" virou "Resultado mensal": cada mês mostra o lucro em R$ (abreviado, ex.: "R$ 1,9k"; o valor cheio aparece ao passar o mouse) com um ponto verde (lucro positivo), vermelho (negativo) ou neutro (zero). Meses depois do selecionado continuam como "···". Quem já tinha o card no Dashboard continua com ele, só com o novo conteúdo.
- **Feature:** novo card "Média mensal" com o gasto médio, o lucro médio por mês e por quantos meses o saldo em caixa cobre o gasto médio. A média usa os últimos 12 meses fechados (sem o mês atual nem meses futuros, que podem ter parcelas já lançadas), só os que têm lançamentos. Já vem no Dashboard de perfis novos; nos perfis existentes, adicione pela gaveta "Adicionar card".
- **Feature:** cards "Meta principal" e "Compra principal" ganharam a linha "Previsão", com o mês e o ano em que a meta/compra deve ser atingida mantendo o lucro médio dos últimos 12 meses fechados (ou "sem previsão" se o lucro médio não for positivo).
- **Feature:** "Nova saída" ganhou o modo "Fatura", para lançar a fatura do cartão de crédito de uma vez: nome, data do pagamento, valor total e os itens da fatura (descrição, valor, tags, parcela no formato "2/10" e marcação "Fixo"). Cada item vira uma saída normal na data do pagamento, então gráficos por tag, totais do mês e o CSV continuam funcionando. A fatura só pode ser registrada quando a soma dos itens bate exatamente com o total (a tela mostra quanto falta ou quanto passou, com o botão "Lançar diferença em Outros"). O modo "Saída simples" continua igual.
- **Feature:** fatura pode ser salva como rascunho ("Salvar rascunho") e continuada depois — o rascunho é carregado ao abrir o modo "Fatura" de novo, some ao registrar a fatura e pode ser descartado.
- **Feature:** ao abrir uma fatura nova, os itens já vêm sugeridos a partir da fatura anterior: parcelas em andamento voltam na parcela seguinte (ex.: "2/10" vira "3/10") e gastos marcados como "Fixo" voltam sempre (sem a parcela, se ela já tinha terminado). Parcelas que terminaram e gastos avulsos não voltam. O nome da fatura também vem da anterior; o total começa vazio.
- **Feature:** em Movimentações e no card "Movimento do mês", os itens de fatura mostram o nome da fatura e abrem a fatura completa (itens, subtotal de gastos fixos e variáveis, total), onde dá para editar ou excluir a fatura inteira. Itens de fatura não são editados nem excluídos sozinhos, para não quebrar a soma.
- **Feature:** rendimento do caixa. Em Configurações → "Rendimento do caixa" dá para ativar a regra de rendimento do perfil: % do CDI, carência em dias corridos (contada por depósito; 0 = sem carência), se o rendimento da carência é creditado de forma retroativa quando ela termina, e a tag que marca a entrada de rendimento. O cálculo usa a taxa CDI diária da API pública do Banco Central (guardada no app, funciona offline com a última taxa conhecida), considera que as saídas usam primeiro o dinheiro mais antigo e que o dinheiro que sai antes de completar a carência não rende.
- **Feature:** card "Saldo em caixa" mostra o rendimento estimado do mês até hoje (e quanto ainda está em carência, que pode se perder se o dinheiro sair antes). No último dia do mês, "Confirmar" lança o valor como entrada com a tag do rendimento e "Ajustar" permite informar o valor real antes de lançar; depois de lançado aparece "✓ lançado" com a opção "Editar". O mesmo mês nunca é lançado duas vezes. Se o mês anterior ficou sem lançar (o app não foi aberto no último dia), ele aparece para confirmar, ajustar ou dispensar ("Dispensar" esconde o aviso daquele mês de vez, sem lançar nada). Sem nenhuma taxa CDI disponível (ex.: primeiro uso sem internet), "Ajustar" continua disponível para lançar o valor à mão.

---

# CashVault — v0.3.2

## Fixes
- **Fix:** modo de edição do Dashboard podia travar com o erro "Maximum update depth exceeded" e gerar aumento de consumo de CPU — as constraints de tamanho de cada card eram recriadas (nova closure) a cada render, o que fazia o `react-grid-layout` (que compara o layout por referência) achar que houve mudança externa e disparar `onLayoutChange` em loop infinito.
- **Fix:** adicionar ou mover dois cards do Dashboard em sequência rápida podia perder um deles — as chamadas de salvamento do layout são assíncronas e não há garantia de que cheguem ao banco na mesma ordem em que foram disparadas, então a mais antiga podia sobrescrever a mais nova (o card só reaparecia depois de recarregar o app). Os salvamentos agora são encadeados em sequência.

---

# CashVault — v0.3.1

## Features
- **Feature:** largura dos cards do Dashboard agora pode ser ajustada em qualquer uma das 6 colunas do grid (antes só havia 3 larguras possíveis, em saltos de 1/3). "Lucro do mês", "Saldo em caixa" e "Variação mensal" ganharam opções de largura mais estreitas que antes não existiam; "Entradas/Saídas por tag" agora também aceitam largura estreita (1x2/1x3).
- **Feature:** cada card do Dashboard agora tem um "?" no canto superior direito — passar o mouse mostra o que aquele card exibe; a mesma dica aparece ao passar o mouse sobre cada opção na gaveta "Adicionar card".
- **Feature:** o card "Movimento do mês" foi dividido em dois: "Resumo do mês" (recebido, despesas, despesas previstas e os atalhos "+ Entrada"/"+ Saída") e "Movimento do mês" (só a lista de lançamentos). Quem já customizou o Dashboard precisa adicionar "Resumo do mês" manualmente pela gaveta "Adicionar card".
- **Feature:** no card "Resumo do mês", a despesa prevista não ocupa mais uma linha própria — aparece como um "⏳" ao lado do valor de despesas, com o valor previsto no tooltip ao passar o mouse.
- **Feature:** duração da animação dos gráficos do Dashboard (donut de meta/compra/tag e fluxo de caixa) reduzida de ~900-1000ms para 250ms.

## Fixes
- **Fix:** removidos os textos redundantes "recebido − despesas do mês" (Lucro do mês) e "acumulado · ajustado pelo que entra e sai" (Saldo em caixa) — a informação já está no tooltip "?" do card.

---

# CashVault — v0.3.0

## Features
- **Feature:** mais opções de tema escuro em Configurações → Aparência. O padrão "Escuro" agora é uma paleta cinza neutra ("Slate Graphite") com destaque ciano; o roxo de antes continua disponível como tema separado, renomeado para "Violet Dark"; e tem também um novo tema "Midnight Blue" (azul). O destaque (botão primário, valores em foco, gráficos) muda de cor de acordo com o tema ativo.
- **Feature:** Dashboard ganhou um card "Compra principal" ao lado do "Meta principal", mostrando a primeira compra futura cadastrada (mesmo padrão visual, progresso vs saldo acumulado).
- **Feature:** os gráficos de pizza "Entradas/Saídas por tag" agora mostram o total no centro do donut; valores acima de R$ 10.000 aparecem abreviados ("R$ 12,3k", "R$ 1,2mi") pra caber no espaço.
- **Feature:** Dashboard totalmente customizável — um botão "✎ Personalizar" liga um modo de edição em que dá pra arrastar, redimensionar (9 tamanhos, de compacto até largura cheia) e remover/adicionar qualquer um dos cards existentes pela gaveta "Adicionar card"; o layout é salvo automaticamente por perfil. "✓ Concluir" mantém as mudanças; "✕ Cancelar" desfaz tudo que foi feito desde que entrou no modo de edição.
- **Feature:** ícone do app trocado (escudo com cifrão), com o mesmo ícone agora também aparecendo no canto superior esquerdo da barra lateral, ao lado do nome do app e do perfil ativo.
- **Feature:** "Meta principal" e "Compra principal" do Dashboard agora são escolhidas manualmente — uma estrela (★) em cada linha da tela Metas & Compras marca qual meta/compra aparece lá; sem nenhuma marcada, continua usando a mais antiga cadastrada (comportamento de antes).
- **Feature:** janela do app agora abre em 1550×960 (era 1280×860), com mais espaço pro novo Dashboard customizável.
- **Feature:** no modo de edição do Dashboard, um contorno tracejado marca exatamente até onde a área é editável — útil quando a janela é maximizada numa tela larga e sobra espaço vazio ao lado dos cards.
- **Feature:** barra de rolagem (vertical e horizontal) mais grossa e visível em toda a tela — a versão anterior (5px, quase transparente) era difícil de notar quando havia conteúdo pra rolar.

## Fixes
- **Fix:** card "Lucro do mês" no Dashboard tinha cor de fundo fixa (hex do tema escuro) que não mudava no tema claro.
- **Fix:** textos em amarelo no Dashboard (alerta de conta pendente, "despesas previstas", "faltam para a meta") ficavam praticamente ilegíveis no tema claro — trocados de `amber-200`/`amber-300` para `amber-600`.
- **Fix:** títulos dos cards e labels de mês/variação percentual no Dashboard estavam com fonte pequena demais comparado ao menu lateral.

---

# CashVault — v0.2.0

## Features
- **Feature:** seção "Backup" em Configurações — escolha uma pasta e o app copia automaticamente o `.db` pra lá (sobrescrevendo o backup anterior) toda vez que o app é aberto, com opção de trocar a pasta ou desativar o backup automático; também é possível importar um arquivo `.db` escolhido para restaurar o banco (substitui todos os dados atuais, pede confirmação antes e reinicia o app sozinho depois de importar).
- **Feature:** botão "Importar CSV" em Movimentações, ao lado do "Exportar CSV" — lê o mesmo formato que a exportação gera e cria os lançamentos no perfil atual, tolerando CSV editado no Excel em pt-BR (separador `;`, valor com vírgula decimal, data `dd/mm/aaaa`); linhas inválidas são puladas e reportadas, sem travar o restante da importação.
- **Feature:** dois gráficos de pizza no Dashboard — "Entradas por tag" e "Saídas por tag" do mês selecionado. Lançamentos sem tag aparecem como "Sem tag"; a partir da 6ª tag as demais são somadas em "Outros" pra não poluir o gráfico.

---

# CashVault — v0.1.1

## Features
- **Feature:** tecla Esc agora fecha qualquer modal aberto (Nova entrada/saída, Conta, Marcar como paga, Meta/compra futura, Parcelas), igual ao clique no ✕/fora.
- **Feature:** fechar um modal com alterações não salvas (Esc, clique fora ou ✕) agora pede confirmação antes de descartar os dados — vale para Nova entrada/saída, Conta, Marcar como paga e Meta/compra futura.
- **Feature:** seletor de tags em Nova entrada/saída agora mostra só as mais usadas (top 8) com um botão "+" pra buscar entre as demais ou criar uma tag nova na hora, sem precisar sair do modal.

## Fixes
- **Fix:** compras parceladas nunca conseguiam ser salvas — a primeira parcela violava a CHECK constraint da tabela `transactions` (`installment_group_id` ficava `NULL` enquanto `installment_index`/`installment_count` já vinham preenchidos).
- **Fix:** tela de Movimentações não tinha a linha divisória entre lançamentos que já existia em Contas, Tags e Metas/Compras futuras.
- **Fix:** todo diálogo de confirmação do app (excluir conta, tag, lançamento, grupo de parcelas ou perfil) usava `window.confirm()`, que não funciona nesse WebView — a ação seguia direto sem pausar pra confirmação nenhuma. Trocado por um modal de confirmação próprio (`ConfirmModal`), no mesmo estilo visual do resto do app.

---

# CashVault — v0.1.0

## Features
- **Feature:** multi-perfil, com perfil ativo lembrado entre reinícios e troca/criação/exclusão em Configurações.
- **Feature:** lançamentos de entrada e saída, à vista ou parcelado (compra parcelada gera N lançamentos mensais reais, com edição/exclusão por parcela ou pelo grupo inteiro).
- **Feature:** Dashboard com saldo/lucro/movimento do período, gráfico de fluxo, meta principal e aviso de contas pendentes.
- **Feature:** tela de Movimentações com filtro por ano/mês/tags e exportação CSV respeitando o filtro atual.
- **Feature:** contas recorrentes (mensais/anuais) com status derivado da existência de lançamento pago no período.
- **Feature:** metas de longo prazo e compras futuras, com progresso sempre vs saldo total acumulado do perfil (sem reset anual).
- **Feature:** tags N-pra-N nas movimentações, com filtro por múltiplas tags (OR) e gerenciador de tags.
- **Feature:** tema claro/escuro e logger em arquivo, acessível via Configurações → Diagnóstico → Abrir pasta de logs.
