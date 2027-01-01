# Зимний переход · Winter Crossing

[Ролик](https://raw.githubusercontent.com/urijpopov475-debug/frostline09/main/dist/Frostline09-Crossing.mp4) · [Обложка 2560 × 1440](../dist/Frostline09-Crossing.png) · [Сцена](Frostline09.blend?raw=true) · [Звук](crossing.wav?raw=true)

Открой `Frostline09.blend` в Blender 4.3.2. Нажми **Пробел** для воспроизведения, **Numpad 0** для переключения вида из камеры, **F12** для рендера текущего кадра. В рабочем окне используется упрощённое освещение. Цвет неба, свет окон и тени видны в режиме Rendered и на рендере.

| Кадры | Камера | Что в кадре |
| --- | --- | --- |
| 1–60 | A | Выход на мост с западного берега |
| 61–132 | B | Сопровождение локомотива |
| 133–192 | C | Проход над руслом к восточному берегу |
| 194 | D | Отдельная постановка для обложки за пределами ролика |

Один метр равен одной единице Blender. Ось X идёт вдоль пути, головка рельса находится на высоте Z = 0. Поезд движется со скоростью 76,5 км/ч. Вращение колёс рассчитано по радиусу 56 см. Кузова качаются независимо от колёсных пар.

Состав, мост, скалы, лёд, лес, снег и камеры разложены по коллекциям. В сцену упакованы стереодорожка и [IBM Plex Sans Condensed](../assets/fonts/OFL-IBMPlexSans.txt). Копия WAV рядом со сценой нужна для отдельного монтажа и повторной сборки MP4.

## Получить ролик из сцены

Из корня проекта выполни команды с установленными Blender и FFmpeg. Для рендера достаточно процессора. Сначала записываются 192 кадра PNG, затем они объединяются со звуком.

```sh
blender -b blender/Frostline09.blend -o //frames/fl09_#### -a
ffmpeg -framerate 24 -start_number 1 -i blender/frames/fl09_%04d.png -i blender/crossing.wav -c:v libx264 -preset slow -crf 18 -maxrate 8800k -bufsize 11000k -pix_fmt yuv420p -threads 4 -c:a aac -b:a 160k -movflags +faststart -shortest crossing.mp4
```

## Создать сцену из исходников

Вручную сделанные изменения сохраняй в отдельной копии. Генератор ниже запишет новую сцену, WAV и обложку в `target/crossing`. Нужны только встроенный Python Blender 4.3 и файлы проекта. `mix.py` использует оригинальные эффекты из `assets/sfx`.

```sh
blender -b --factory-startup --python-exit-code 1 -P blender/build_scene.py -- --out target/crossing --save --preview 194 --width 2560 --samples 16
```

## English

Open the packed scene in Blender 4.3.2. Press **Space** to play the eight-second sequence or **F12** to render a frame. The timeline switches cameras at frames 61 and 133. Frame 194 is a separate cover shot. The commands above render the film with stereo sound or rebuild the scene from source in a separate directory.
