import { describe, expect, it } from 'vitest';
import raw from '../src/lib/i18n/locales/server.pt-BR.json';
import { compileTable, translateWith } from '../src/lib/utils/server-text';

const table = compileTable(raw);

describe('backend text translation', () => {
  it('compiles every pattern', () => {
    expect(table.patterns.length).toBe(raw.patterns.length);
  });

  it('translates exact sentences', () => {
    expect(translateWith(table, 'Installed and verified.')).toBe('Instalado e verificado.');
  });

  it('translates sentences with values', () => {
    expect(translateWith(table, 'Works in OpenCode with limitations.')).toBe('Funciona no OpenCode com limitações.');
    expect(translateWith(table, 'Branch or tag "dev" not found in the repository.')).toBe(
      'Branch ou tag "dev" não encontrada no repositório.',
    );
    expect(translateWith(table, 'Major version change 1.0.0 → 2.0.0')).toBe(
      'Mudança de versão principal 1.0.0 → 2.0.0',
    );
  });

  it('translates the results of official commands', () => {
    expect(
      translateWith(
        table,
        'The command reported no error, but the installed version is still 1.19.1. Its output says what happened.',
      ),
    ).toBe(
      'O comando não informou erro, mas a versão instalada continua 1.19.1. A saída do comando mostra o que aconteceu.',
    );
    expect(
      translateWith(
        table,
        'Nothing changed: Claude Code says 1.3.0 is the newest version its marketplace offers. The marketplace decides which version Claude Code installs.',
      ),
    ).toBe(
      'Nada mudou: o Claude Code diz que 1.3.0 é a versão mais nova que o marketplace dele oferece. É o marketplace que decide qual versão o Claude Code instala.',
    );
  });

  it('translates the part after a label', () => {
    expect(translateWith(table, 'Agent Skill: Loaded at startup from the plugins folder.')).toBe(
      'Agent Skill: Carregado na inicialização a partir da pasta de plugins.',
    );
  });

  it('leaves unknown text unchanged', () => {
    expect(translateWith(table, 'Something new from the server')).toBe('Something new from the server');
  });
});
