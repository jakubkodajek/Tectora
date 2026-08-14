/* The persisted project shape.
 *
 * What matters here is not the happy path but everything else: the database
 * holds rows written by older builds and by a different tool, and parsing must
 * never throw. A project that cannot be opened is worse than an empty one.
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import {
  EMPTY_BUILDING,
  firstBuilding,
  parseProjectData,
  PROJECT_DATA_VERSION,
  PROJECT_QUERY_PARAM,
  projectEditorPath,
  singleBuilding,
} from '../src/project-data.ts';

const SQUARE: [number, number][] = [[0, 0], [10, 0], [10, 8], [0, 8]];

describe('round trip', () => {
  it('what goes in comes back out', () => {
    const b = {
      name: 'main house',
      points: SQUARE,
      edgeTypes: ['eave', 'gable', 'eave', 'gable'] as const,
      pitchDeg: 35,
      wallHeightM: 2.5,
      eaveHeightM: 0,
    };
    const back = firstBuilding(parseProjectData(singleBuilding({ ...b, edgeTypes: [...b.edgeTypes] })));

    assert.deepEqual(back.points, SQUARE);
    assert.deepEqual(back.edgeTypes, ['eave', 'gable', 'eave', 'gable']);
    assert.equal(back.pitchDeg, 35);
    assert.equal(back.name, 'main house');
  });

  it('survives a trip through JSON', () => {
    const stored = JSON.parse(
      JSON.stringify(
        singleBuilding({ ...EMPTY_BUILDING, points: SQUARE, edgeTypes: SQUARE.map(() => 'eave') }),
      ),
    );
    assert.deepEqual(firstBuilding(parseProjectData(stored)).points, SQUARE);
  });
});

describe('reading what older builds wrote', () => {
  it('accepts the flat shape without a buildings array', () => {
    // This is what the first MCP builds stored.
    const d = parseProjectData({
      points: SQUARE,
      edgeTypes: ['eave', 'gable', 'eave', 'gable'],
      pitchDeg: 40,
    });
    assert.equal(d.buildings.length, 1);
    assert.deepEqual(firstBuilding(d).points, SQUARE);
    assert.equal(firstBuilding(d).pitchDeg, 40);
    // Fields the old shape did not have fall back to sane values.
    assert.equal(firstBuilding(d).wallHeightM, EMPTY_BUILDING.wallHeightM);
  });

  it('stamps the current version onto old data', () => {
    const d = parseProjectData({ points: SQUARE, edgeTypes: [] });
    assert.equal(d.version, PROJECT_DATA_VERSION);
  });
});

describe('never throws on rubbish', () => {
  for (const [label, input] of [
    ['null', null],
    ['undefined', undefined],
    ['a number', 42],
    ['a string', 'roof'],
    ['an empty object', {}],
    ['an empty array', []],
    ['points that are not points', { points: [1, 'a', null, [1]] }],
    ['a building that is not an object', { buildings: [null, 7] }],
    ['NaN in the pitch', { points: SQUARE, pitchDeg: NaN }],
    ['infinite coordinates', { points: [[0, 0], [Infinity, 0], [1, 1]] }],
  ] as const) {
    it(label, () => {
      const d = parseProjectData(input);
      assert.ok(d.buildings.length >= 1, 'always yields at least one building');
      assert.ok(Number.isFinite(firstBuilding(d).pitchDeg), 'pitch is a real number');
      for (const p of firstBuilding(d).points) {
        assert.ok(Number.isFinite(p[0]) && Number.isFinite(p[1]));
      }
    });
  }
});

describe('edge types line up with points', () => {
  it('pads a short array', () => {
    const b = firstBuilding(parseProjectData({ points: SQUARE, edgeTypes: ['gable'] }));
    assert.equal(b.edgeTypes.length, 4);
    assert.deepEqual(b.edgeTypes, ['gable', 'eave', 'eave', 'eave']);
  });

  it('trims a long array', () => {
    const b = firstBuilding(
      parseProjectData({
        points: SQUARE,
        edgeTypes: ['eave', 'eave', 'eave', 'eave', 'gable', 'gable'],
      }),
    );
    assert.equal(b.edgeTypes.length, 4);
  });

  it('turns an unknown type into an eave', () => {
    const b = firstBuilding(
      parseProjectData({ points: SQUARE, edgeTypes: ['wall', 42, null, 'gable'] }),
    );
    assert.deepEqual(b.edgeTypes, ['eave', 'eave', 'eave', 'gable']);
  });

  it('drops broken points and keeps the types aligned', () => {
    const b = firstBuilding(
      parseProjectData({
        points: [[0, 0], 'nope', [10, 0], [10, 8]],
        edgeTypes: ['gable', 'gable', 'gable', 'gable'],
      }),
    );
    assert.equal(b.points.length, 3);
    assert.equal(b.edgeTypes.length, 3, 'one type per surviving point');
  });
});

describe('an outline still being drawn', () => {
  it('survives the round trip through storage', () => {
    // The editor stores a half-drawn building between clicks. If `closed`
    // did not come back out, the third point would look like a finished
    // triangle and the fourth corner could never be added.
    const half = singleBuilding({
      ...EMPTY_BUILDING,
      points: [[0, 0], [12, 0], [12, 8]],
      edgeTypes: ['eave', 'eave', 'eave'],
      closed: false,
    });
    const back = parseProjectData(JSON.parse(JSON.stringify(half)));
    assert.equal(firstBuilding(back).closed, false);
  });

  it('a project stored before the flag existed is a finished roof', () => {
    const old = {
      version: 1,
      buildings: [
        {
          points: [[0, 0], [12, 0], [12, 8], [0, 8]],
          edgeTypes: ['eave', 'eave', 'eave', 'eave'],
          pitchDeg: 35,
          wallHeightM: 2.5,
          eaveHeightM: 0,
        },
      ],
    };
    assert.equal(firstBuilding(parseProjectData(old)).closed, true);
  });

  it('too few points is not closed whatever was stored', () => {
    const stub = { version: 1, buildings: [{ points: [[0, 0]], edgeTypes: [] }] };
    assert.equal(firstBuilding(parseProjectData(stub)).closed, false);
  });
});

describe('the link into the editor', () => {
  it('uses the parameter the editor actually reads', () => {
    // MCP built `?id=`, the editor read `?project=`, and nobody noticed
    // because neither side could see the other. Both read this now.
    assert.equal(PROJECT_QUERY_PARAM, 'project');
    assert.equal(projectEditorPath('abc123'), '/editor?project=abc123');
  });

  it('escapes an id that would otherwise break the query', () => {
    assert.equal(projectEditorPath('a b&c=d'), '/editor?project=a%20b%26c%3Dd');
  });
});
