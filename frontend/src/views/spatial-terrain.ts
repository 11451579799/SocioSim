import * as THREE from 'three'
import elevationUrl from './spatial-elevation.bin?url'

type Coordinate = [number, number]

// The geographic mask is the original SocioSim schematic outline.
const LAND: Coordinate[][] = [
  [
    [73, 40], [76, 40], [79, 43], [80, 46], [85, 49], [89, 48], [91, 46], [96, 43],
    [104, 42], [111, 44], [116, 46], [117, 50], [121, 51], [123, 53], [127, 52],
    [130, 49], [134, 48], [133, 45], [130, 43], [127, 41], [124, 39], [121, 40],
    [120, 38], [122, 37], [120, 35], [121, 33], [122, 31], [121, 29], [120, 27],
    [118, 25], [115, 23], [112, 22], [110, 21], [108, 22], [107, 21], [105, 23],
    [102, 22], [100, 22], [98, 24], [97, 28], [93, 29], [90, 28], [87, 28],
    [84, 29], [81, 31], [78, 33], [79, 35], [75, 37], [74, 38],
  ],
  [[108.6, 19.4], [110.2, 20], [111, 19.7], [110.6, 18.7], [109.6, 18.3]],
  [[120, 23.1], [121, 24.9], [122, 25.3], [121.6, 23.9], [120.7, 22.1]],
]

const width = 128
const height = 80
const longitudeScale = .204
const latitudeScale = .25
let elevationCache: Promise<DataView> | undefined

// Signed metre samples, little endian, 72–136° E and 17–54° N, NW to SE.
// Mapzen Terrain Tiles, Terrarium z4: https://registry.opendata.aws/terrain-tiles/
export function loadElevation() {
  elevationCache ??= fetch(elevationUrl).then(async response => {
    if (!response.ok) throw new Error('Elevation data unavailable')
    const bytes = await response.arrayBuffer()
    if (bytes.byteLength !== width * height * 2) throw new Error('Invalid elevation window')
    return new DataView(bytes)
  }).catch(error => {
    elevationCache = undefined
    throw error
  })
  return elevationCache
}

export function mapPoint(lon: number, lat: number, y = 0) {
  return new THREE.Vector3((lon - 104) * longitudeScale, y, (35.5 - lat) * latitudeScale)
}

function reliefAt(dem: DataView, lon: number, lat: number) {
  const x = THREE.MathUtils.clamp((lon - 72) / 64 * (width - 1), 0, width - 1)
  const y = THREE.MathUtils.clamp((54 - lat) / 37 * (height - 1), 0, height - 1)
  const column = Math.min(width - 2, Math.floor(x))
  const row = Math.min(height - 2, Math.floor(y))
  const sample = (dx: number, dy: number) => dem.getInt16(2 * ((row + dy) * width + column + dx), true)
  const north = THREE.MathUtils.lerp(sample(0, 0), sample(1, 0), x - column)
  const south = THREE.MathUtils.lerp(sample(0, 1), sample(1, 1), x - column)
  const elevation = THREE.MathUtils.lerp(north, south, y - row)
  return .17 + Math.max(0, elevation) / 4_700
}

export function createTerrain(scene: THREE.Scene, dem: DataView, light: boolean) {
  const background = new THREE.Color(light ? '#ded4c1' : '#171a17')
  const fine = new THREE.LineBasicMaterial({ color: light ? '#8f8573' : '#84917d', opacity: .26, transparent: true })
  const major = new THREE.LineBasicMaterial({ color: light ? '#685b4b' : '#a6a098', opacity: .38, transparent: true })
  scene.background = background
  const base = new THREE.Mesh(new THREE.PlaneGeometry(70, 70), new THREE.MeshBasicMaterial({ color: background }))
  base.rotation.x = -Math.PI / 2
  base.position.y = -.62
  scene.add(base)

  const grid = [[], []] as THREE.Vector3[][]
  for (let lon = 65; lon <= 145; lon += 5) {
    grid[lon % 10 ? 0 : 1].push(mapPoint(lon, 13, -.60), mapPoint(lon, 57, -.60))
  }
  for (let lat = 15; lat <= 55; lat += 5) {
    grid[lat % 10 ? 0 : 1].push(mapPoint(63, lat, -.60), mapPoint(145, lat, -.60))
  }
  grid.forEach((points, index) => scene.add(new THREE.LineSegments(
    new THREE.BufferGeometry().setFromPoints(points), index ? major : fine,
  )))

  const terrainMaterial = new THREE.MeshStandardMaterial({ color: '#ffffff', roughness: .92 })
  const low = new THREE.Color(light ? '#878e74' : '#3b5350')
  const high = new THREE.Color(light ? '#f5e8c8' : '#c2b494')
  const isoline = new THREE.Color(light ? '#576b60' : '#c6caaa')
  terrainMaterial.onBeforeCompile = shader => {
    shader.uniforms.reliefLow = { value: low }
    shader.uniforms.reliefHigh = { value: high }
    shader.uniforms.contourInk = { value: isoline }
    shader.vertexShader = shader.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 terrainPoint;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\n terrainPoint = position;')
    shader.fragmentShader = shader.fragmentShader.replace('#include <common>', `#include <common>
      varying vec3 terrainPoint;
      uniform vec3 reliefLow;
      uniform vec3 reliefHigh;
      uniform vec3 contourInk;`)
      .replace('#include <color_fragment>', `#include <color_fragment>
        float raised = max(0.0, terrainPoint.y - 0.17);
        float index = raised * (4700.0 / 400.0);
        float contour = 1.0 - smoothstep(0.035, min(0.42, fwidth(index) + 0.08), abs(fract(index + 0.5) - 0.5));
        contour *= smoothstep(0.016, 0.046, raised);
        float luma = smoothstep(0.0, 1.3, raised);
        float terrace = (floor(index) + smoothstep(0.35, 0.65, fract(index))) / (1.3 * 4700.0 / 400.0);
        diffuseColor.rgb *= mix(reliefLow, reliefHigh, mix(luma, clamp(terrace, 0., 1.), .36));
        diffuseColor.rgb = mix(diffuseColor.rgb, contourInk, contour * 0.23);
        `)
  }
  const stratum = [
    new THREE.MeshStandardMaterial({ color: light ? '#b2a18c' : '#293633', roughness: .94, side: THREE.DoubleSide }),
    new THREE.MeshStandardMaterial({ color: light ? '#cabcaa' : '#666153', roughness: .94, side: THREE.DoubleSide }),
    new THREE.MeshStandardMaterial({ color: light ? '#a59580' : '#30352d', roughness: .94, side: THREE.DoubleSide }),
  ]
  const seamMaterial = new THREE.LineBasicMaterial({ color: light ? '#6d6658' : '#b1a483', transparent: true, opacity: .59 })
  const normals = new THREE.Vector3()
  const surfaces: THREE.Mesh[] = []

  for (const outline of LAND) {
    const faces = THREE.ShapeUtils.triangulateShape(outline.map(([x, y]) => new THREE.Vector2(x, y)), [])
    const positions: number[] = []
    const normalValues: number[] = []
    const indices: number[] = []
    for (const face of faces) {
      const [a, b, c] = face.map(i => outline[i])
      const steps = 22
      const vertices: number[][] = []
      for (let u = 0; u <= steps; u++) {
        vertices[u] = []
        for (let v = 0; v <= steps - u; v++) {
          const lon = a[0] + ((b[0] - a[0]) * u + (c[0] - a[0]) * v) / steps
          const lat = a[1] + ((b[1] - a[1]) * u + (c[1] - a[1]) * v) / steps
          const point = mapPoint(lon, lat, reliefAt(dem, lon, lat))
          const slopeX = (reliefAt(dem, lon + .1, lat) - reliefAt(dem, lon - .1, lat)) / (.2 * longitudeScale)
          const slopeZ = (reliefAt(dem, lon, lat - .1) - reliefAt(dem, lon, lat + .1)) / (.2 * latitudeScale)
          normals.set(-slopeX, 1, -slopeZ).normalize()
          vertices[u][v] = positions.length / 3
          positions.push(point.x, point.y, point.z)
          normalValues.push(normals.x, normals.y, normals.z)
        }
      }
      const upward = (b[0] - a[0]) * (c[1] - a[1]) > (b[1] - a[1]) * (c[0] - a[0])
      const triangle = (i: number, j: number, k: number) => indices.push(i, upward ? j : k, upward ? k : j)
      for (let u = 0; u < steps; u++) {
        for (let v = 0; v < steps - u; v++) {
          triangle(vertices[u][v], vertices[u + 1][v], vertices[u][v + 1])
          if (v < steps - u - 1) triangle(vertices[u + 1][v], vertices[u + 1][v + 1], vertices[u][v + 1])
        }
      }
    }
    const geometry = new THREE.BufferGeometry()
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3))
    geometry.setAttribute('normal', new THREE.Float32BufferAttribute(normalValues, 3))
    geometry.setIndex(indices)
    const surface = new THREE.Mesh(geometry, terrainMaterial)
    surfaces.push(surface)
    scene.add(surface)

    const rim = outline.flatMap(([lon, lat], index) => {
      const [nextLon, nextLat] = outline[(index + 1) % outline.length]
      // Match the edge tessellation of the relief cap.
      return Array.from({ length: 22 }, (_, step) => {
        const x = THREE.MathUtils.lerp(lon, nextLon, step / 22)
        const z = THREE.MathUtils.lerp(lat, nextLat, step / 22)
        return mapPoint(x, z, reliefAt(dem, x, z))
      })
    })
    const layers = [undefined, -.05, -.16, -.47]
    for (let layer = 0; layer < stratum.length; layer++) {
      const band: number[] = []
      for (let index = 0; index < rim.length; index++) {
        const from = rim[index]
        const to = rim[(index + 1) % rim.length]
        const fromTop = layers[layer] ?? from.y
        const toTop = layers[layer] ?? to.y
        const bottom = layers[layer + 1]!
        band.push(from.x, fromTop, from.z, to.x, toTop, to.z, from.x, bottom, from.z,
          to.x, toTop, to.z, to.x, bottom, to.z, from.x, bottom, from.z)
      }
      const bandGeometry = new THREE.BufferGeometry()
      bandGeometry.setAttribute('position', new THREE.Float32BufferAttribute(band, 3))
      bandGeometry.computeVertexNormals()
      scene.add(new THREE.Mesh(bandGeometry, stratum[layer]))
      const seam = rim.map(point => new THREE.Vector3(point.x, (layers[layer] ?? point.y) + .006, point.z))
      scene.add(new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints(seam), seamMaterial))
    }
  }

  const probe = new THREE.Raycaster(new THREE.Vector3(), new THREE.Vector3(0, -1, 0))
  return (x: number, z: number) => {
    probe.ray.origin.set(x, 10, z)
    return probe.intersectObjects(surfaces, false)[0]?.point.y
  }
}
