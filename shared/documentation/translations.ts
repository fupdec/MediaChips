import {maintenanceHelp} from './maintenanceHelp'

const playerHotkeys = {
  en: `
    <h2>Player hotkeys</h2>
    <table><thead><tr><th>Hotkey</th><th>Action</th><th>Description</th></tr></thead><tbody>
      <tr><td>Space</td><td>Play/Pause</td><td>Toggle playback.</td></tr>
      <tr><td>X</td><td>Stop</td><td>Stop playback.</td></tr>
      <tr><td>Z or Alt+Left</td><td>Previous video</td><td>Switch to the previous playlist item.</td></tr>
      <tr><td>C or Alt+Right</td><td>Next video</td><td>Switch to the next playlist item.</td></tr>
      <tr><td>Left / Right</td><td>Seek</td><td>Jump backward or forward. Hold Shift for a larger step.</td></tr>
      <tr><td>Up / Down</td><td>Volume</td><td>Increase or decrease volume.</td></tr>
      <tr><td>1 / 2</td><td>Create marks</td><td>Create favorite or bookmark marks at the current time.</td></tr>
      <tr><td>, / .</td><td>Navigate marks</td><td>Jump to previous or next mark.</td></tr>
      <tr><td>F / M</td><td>Display and sound</td><td>Toggle fullscreen or mute.</td></tr>
      <tr><td>P / I</td><td>Panels</td><td>Show or hide the playlist and marks panels.</td></tr>
      <tr><td>A / Shift+A</td><td>Aspect ratio</td><td>Cycle the display aspect ratio forward or backward (Auto, 4:3, 16:9, 16:10, 21:9, 1:1, Stretch, Crop to fill).</td></tr>
      <tr><td>R / Shift+R</td><td>Rotate</td><td>Rotate the picture 90° clockwise or counterclockwise.</td></tr>
      <tr><td>H / V</td><td>Flip</td><td>Mirror the picture horizontally or flip it vertically.</td></tr>
      <tr><td>+ / -</td><td>Zoom</td><td>Zoom the picture in or out (100–400%). Drag with the mouse to move a zoomed picture.</td></tr>
      <tr><td>S</td><td>Zoom to area</td><td>Drag a rectangle over the picture to zoom into it. Esc cancels.</td></tr>
      <tr><td>L</td><td>A-B loop</td><td>Press once to set point A, again to set point B and loop the segment, a third time to turn the loop off. Resets when another video starts.</td></tr>
      <tr><td>J</td><td>Subtitles</td><td>Cycles through the subtitle files found next to a local video (.srt, .vtt): first file, next file, off.</td></tr>
      <tr><td>[ / ]</td><td>Subtitle delay</td><td>Shifts the subtitles later or earlier by 0.1 s. The size and the delay are in the settings menu.</td></tr>
      <tr><td>0</td><td>Reset picture</td><td>Reset aspect ratio, rotation, flips, zoom and color adjustments.</td></tr>
      <tr><td>E</td><td>Edit video</td><td>Open the video editing dialog.</td></tr>
      <tr><td>Esc</td><td>Close player</td><td>Close the player when no dialog is open.</td></tr>
      <tr><td>Ctrl+Del or Alt+Del</td><td>Delete video</td><td>Delete the current video from the app.</td></tr>
      <tr><td>Ctrl+Shift+Del or Alt+Shift+Del</td><td>Delete with file</td><td>Delete the current video and its file from disk.</td></tr>
    </tbody></table>
    <h2>Mouse controls</h2>
    <table><thead><tr><th>Mouse action</th><th>Behavior</th></tr></thead><tbody>
      <tr><td>Left click</td><td>Toggle play or pause.</td></tr>
      <tr><td>Double click / middle click</td><td>Toggle fullscreen.</td></tr>
      <tr><td>Back / forward mouse buttons</td><td>Previous or next video.</td></tr>
      <tr><td>Wheel scroll</td><td>Control volume on video or timeline.</td></tr>
      <tr><td>Alt + wheel</td><td>Navigate marks.</td></tr>
      <tr><td>Ctrl + wheel</td><td>Fine seek adjustment.</td></tr>
      <tr><td>Shift + wheel</td><td>Coarse seek adjustment.</td></tr>
    </tbody></table>
    <h2>Touch gestures</h2>
    <table><thead><tr><th>Gesture</th><th>Behavior</th></tr></thead><tbody>
      <tr><td>Tap</td><td>Toggle play or pause.</td></tr>
      <tr><td>Double-tap left / right half</td><td>Seek backward or forward by 10 seconds.</td></tr>
      <tr><td>Swipe left / right</td><td>Next or previous playlist item.</td></tr>
    </tbody></table>
  `,
  pt: `
    <h2>Atalhos do player</h2>
    <table><thead><tr><th>Atalho</th><th>Ação</th><th>Descrição</th></tr></thead><tbody>
      <tr><td>Space</td><td>Reproduzir/Pausar</td><td>Alterna a reprodução.</td></tr>
      <tr><td>X</td><td>Parar</td><td>Interrompe a reprodução.</td></tr>
      <tr><td>Z ou Alt+Left</td><td>Vídeo anterior</td><td>Alterna para o item anterior da playlist.</td></tr>
      <tr><td>C ou Alt+Right</td><td>Próximo vídeo</td><td>Alterna para o próximo item da playlist.</td></tr>
      <tr><td>Left / Right</td><td>Buscar posição</td><td>Avança ou retrocede. Mantenha Shift pressionado para um passo maior.</td></tr>
      <tr><td>Up / Down</td><td>Volume</td><td>Aumenta ou diminui o volume.</td></tr>
      <tr><td>1 / 2</td><td>Criar marcações</td><td>Cria uma marcação de favorito ou de indicador no momento atual.</td></tr>
      <tr><td>, / .</td><td>Navegar pelas marcações</td><td>Vai para a marcação anterior ou seguinte.</td></tr>
      <tr><td>F / M</td><td>Exibição e som</td><td>Alterna entre tela cheia e mudo.</td></tr>
      <tr><td>P / I</td><td>Painéis</td><td>Mostra ou oculta os painéis de playlist e marcações.</td></tr>
      <tr><td>A / Shift+A</td><td>Proporção</td><td>Alterna a proporção de exibição para frente ou para trás.</td></tr>
      <tr><td>R / Shift+R</td><td>Girar</td><td>Gira a imagem 90° no sentido horário ou anti-horário.</td></tr>
      <tr><td>H / V</td><td>Espelhar</td><td>Espelha a imagem na horizontal ou na vertical.</td></tr>
      <tr><td>+ / -</td><td>Zoom</td><td>Aproxima ou afasta a imagem (100–400%). Arraste com o mouse para mover a imagem ampliada.</td></tr>
      <tr><td>S</td><td>Zoom na área</td><td>Arraste um retângulo sobre a imagem para ampliá-lo. Esc cancela.</td></tr>
      <tr><td>L</td><td>Repetição A-B</td><td>Pressione uma vez para definir o ponto A, de novo para definir o ponto B e repetir o trecho, e uma terceira vez para desativar. É redefinido quando outro vídeo começa.</td></tr>
      <tr><td>J</td><td>Legendas</td><td>Alterna entre os arquivos de legendas ao lado de um vídeo local (.srt, .vtt): primeiro, próximo, desativadas.</td></tr>
      <tr><td>[ / ]</td><td>Atraso das legendas</td><td>Atrasa ou adianta as legendas em 0,1 s. O tamanho e o atraso ficam no menu de configurações.</td></tr>
      <tr><td>0</td><td>Redefinir imagem</td><td>Redefine proporção, rotação, espelhamento, zoom e ajustes de cor.</td></tr>
      <tr><td>E</td><td>Editar vídeo</td><td>Abre a caixa de diálogo de edição do vídeo.</td></tr>
      <tr><td>Esc</td><td>Fechar player</td><td>Fecha o player quando não há nenhuma caixa de diálogo aberta.</td></tr>
      <tr><td>Ctrl+Del ou Alt+Del</td><td>Excluir vídeo</td><td>Exclui o vídeo atual do aplicativo.</td></tr>
      <tr><td>Ctrl+Shift+Del ou Alt+Shift+Del</td><td>Excluir com o arquivo</td><td>Exclui o vídeo atual e seu arquivo do disco.</td></tr>
    </tbody></table>
    <h2>Controles do mouse</h2>
    <table><thead><tr><th>Ação do mouse</th><th>Comportamento</th></tr></thead><tbody>
      <tr><td>Clique esquerdo</td><td>Alterna entre reproduzir e pausar.</td></tr>
      <tr><td>Duplo clique / clique do meio</td><td>Alterna a tela cheia.</td></tr>
      <tr><td>Botões Voltar / Avançar do mouse</td><td>Vídeo anterior ou próximo.</td></tr>
      <tr><td>Roda do mouse</td><td>Controla o volume sobre o vídeo ou a linha do tempo.</td></tr>
      <tr><td>Alt + roda</td><td>Navega pelas marcações.</td></tr>
      <tr><td>Ctrl + roda</td><td>Ajuste fino de posição.</td></tr>
      <tr><td>Shift + roda</td><td>Ajuste amplo de posição.</td></tr>
    </tbody></table>
    <h2>Gestos de toque</h2>
    <table><thead><tr><th>Gesto</th><th>Comportamento</th></tr></thead><tbody>
      <tr><td>Toque</td><td>Alterna entre reproduzir e pausar.</td></tr>
      <tr><td>Toque duplo na metade esquerda / direita</td><td>Recua ou avança 10 segundos.</td></tr>
      <tr><td>Deslizar para a esquerda / direita</td><td>Próximo ou item anterior da playlist.</td></tr>
    </tbody></table>
  `,
  fr: `
    <h2>Raccourcis du lecteur</h2>
    <table><thead><tr><th>Raccourci</th><th>Action</th><th>Description</th></tr></thead><tbody>
      <tr><td>Space</td><td>Lecture / pause</td><td>Bascule la lecture.</td></tr>
      <tr><td>X</td><td>Arrêter</td><td>Arrête la lecture.</td></tr>
      <tr><td>Z ou Alt+Left</td><td>Vidéo précédente</td><td>Passe à l’élément précédent de la liste de lecture.</td></tr>
      <tr><td>C ou Alt+Right</td><td>Vidéo suivante</td><td>Passe à l’élément suivant de la liste de lecture.</td></tr>
      <tr><td>Left / Right</td><td>Rechercher</td><td>Avance ou recule dans la vidéo. Maintenez Shift pour un pas plus grand.</td></tr>
      <tr><td>Up / Down</td><td>Volume</td><td>Augmente ou diminue le volume.</td></tr>
      <tr><td>1 / 2</td><td>Créer des repères</td><td>Crée un repère favori ou un signet à l’instant actuel.</td></tr>
      <tr><td>, / .</td><td>Parcourir les repères</td><td>Va au repère précédent ou suivant.</td></tr>
      <tr><td>F / M</td><td>Affichage et son</td><td>Bascule le plein écran ou le son muet.</td></tr>
      <tr><td>P / I</td><td>Panneaux</td><td>Affiche ou masque les panneaux de liste de lecture et de repères.</td></tr>
      <tr><td>A / Shift+A</td><td>Format d'image</td><td>Parcourt les formats d'affichage vers l'avant ou l'arrière.</td></tr>
      <tr><td>R / Shift+R</td><td>Rotation</td><td>Fait pivoter l'image de 90° dans le sens horaire ou antihoraire.</td></tr>
      <tr><td>H / V</td><td>Miroir</td><td>Retourne l'image horizontalement ou verticalement.</td></tr>
      <tr><td>+ / -</td><td>Zoom</td><td>Agrandit ou réduit l'image (100–400 %). Faites glisser avec la souris pour déplacer l'image agrandie.</td></tr>
      <tr><td>S</td><td>Zoom sur une zone</td><td>Tracez un rectangle sur l'image pour zoomer dessus. Échap annule.</td></tr>
      <tr><td>L</td><td>Boucle A-B</td><td>Un premier appui définit le point A, un deuxième le point B et lance la boucle, un troisième la désactive. Réinitialisée au changement de vidéo.</td></tr>
      <tr><td>J</td><td>Sous-titres</td><td>Parcourt les fichiers de sous-titres placés à côté d'une vidéo locale (.srt, .vtt) : premier, suivant, désactivés.</td></tr>
      <tr><td>[ / ]</td><td>Décalage des sous-titres</td><td>Retarde ou avance les sous-titres de 0,1 s. La taille et le décalage se règlent dans le menu des paramètres.</td></tr>
      <tr><td>0</td><td>Réinitialiser l'image</td><td>Réinitialise le format, la rotation, les retournements, le zoom et les réglages de couleur.</td></tr>
      <tr><td>E</td><td>Modifier la vidéo</td><td>Ouvre la boîte de dialogue de modification de la vidéo.</td></tr>
      <tr><td>Esc</td><td>Fermer le lecteur</td><td>Ferme le lecteur lorsqu’aucune boîte de dialogue n’est ouverte.</td></tr>
      <tr><td>Ctrl+Del ou Alt+Del</td><td>Supprimer la vidéo</td><td>Supprime la vidéo actuelle de l’application.</td></tr>
      <tr><td>Ctrl+Shift+Del ou Alt+Shift+Del</td><td>Supprimer avec le fichier</td><td>Supprime la vidéo actuelle et son fichier du disque.</td></tr>
    </tbody></table>
    <h2>Commandes de la souris</h2>
    <table><thead><tr><th>Action de la souris</th><th>Comportement</th></tr></thead><tbody>
      <tr><td>Clic gauche</td><td>Bascule entre lecture et pause.</td></tr>
      <tr><td>Double-clic / clic molette</td><td>Bascule le plein écran.</td></tr>
      <tr><td>Boutons précédent / suivant</td><td>Vidéo précédente ou suivante.</td></tr>
      <tr><td>Molette</td><td>Contrôle le volume sur la vidéo ou la timeline.</td></tr>
      <tr><td>Alt + molette</td><td>Parcourt les repères.</td></tr>
      <tr><td>Ctrl + molette</td><td>Ajustement précis de la position.</td></tr>
      <tr><td>Shift + molette</td><td>Ajustement grossier de la position.</td></tr>
    </tbody></table>
    <h2>Gestes tactiles</h2>
    <table><thead><tr><th>Geste</th><th>Comportement</th></tr></thead><tbody>
      <tr><td>Appui</td><td>Bascule entre lecture et pause.</td></tr>
      <tr><td>Double appui moitié gauche / droite</td><td>Recule ou avance de 10 secondes.</td></tr>
      <tr><td>Balayage gauche / droite</td><td>Vidéo suivante ou précédente.</td></tr>
    </tbody></table>
  `,
  ru: `
    <h2>Горячие клавиши плеера</h2>
    <table><thead><tr><th>Клавиша</th><th>Действие</th><th>Описание</th></tr></thead><tbody>
      <tr><td>Space</td><td>Воспроизведение / пауза</td><td>Переключает воспроизведение.</td></tr>
      <tr><td>X</td><td>Стоп</td><td>Останавливает воспроизведение.</td></tr>
      <tr><td>Z или Alt+Left</td><td>Предыдущее видео</td><td>Переходит к предыдущему элементу плейлиста.</td></tr>
      <tr><td>C или Alt+Right</td><td>Следующее видео</td><td>Переходит к следующему элементу плейлиста.</td></tr>
      <tr><td>Left / Right</td><td>Перемотка</td><td>Перематывает назад или вперед. С Shift шаг больше.</td></tr>
      <tr><td>Up / Down</td><td>Громкость</td><td>Увеличивает или уменьшает громкость.</td></tr>
      <tr><td>1 / 2</td><td>Создать метки</td><td>Создает метку избранного или закладку в текущей позиции.</td></tr>
      <tr><td>, / .</td><td>Переход по меткам</td><td>Переходит к предыдущей или следующей метке.</td></tr>
      <tr><td>F / M</td><td>Экран и звук</td><td>Переключает полный экран или звук.</td></tr>
      <tr><td>P / I</td><td>Панели</td><td>Показывает или скрывает плейлист и список меток.</td></tr>
      <tr><td>A / Shift+A</td><td>Соотношение сторон</td><td>Переключает формат картинки вперёд или назад (Авто, 4:3, 16:9, 16:10, 21:9, 1:1, Растянуть, Обрезать по окну).</td></tr>
      <tr><td>R / Shift+R</td><td>Поворот</td><td>Поворачивает картинку на 90° по или против часовой стрелки.</td></tr>
      <tr><td>H / V</td><td>Отражение</td><td>Отражает картинку по горизонтали или по вертикали.</td></tr>
      <tr><td>+ / -</td><td>Масштаб</td><td>Приближает или отдаляет картинку (100–400%). Увеличенную картинку можно перетаскивать мышью.</td></tr>
      <tr><td>S</td><td>Зум по области</td><td>Выделите рамкой область на картинке, чтобы приблизить её. Esc — отмена.</td></tr>
      <tr><td>L</td><td>Повтор A–B</td><td>Первое нажатие задаёт точку A, второе — точку B и зацикливает отрезок, третье выключает повтор. Сбрасывается при смене видео.</td></tr>
      <tr><td>J</td><td>Субтитры</td><td>Переключает файлы субтитров рядом с локальным видео (.srt, .vtt): первый, следующий, выключены.</td></tr>
      <tr><td>[ / ]</td><td>Задержка субтитров</td><td>Сдвигает субтитры позже или раньше на 0,1 с. Размер и задержка — в меню настроек.</td></tr>
      <tr><td>0</td><td>Сброс изображения</td><td>Сбрасывает соотношение сторон, поворот, отражение, масштаб и цветокоррекцию.</td></tr>
      <tr><td>E</td><td>Редактировать видео</td><td>Открывает диалог редактирования видео.</td></tr>
      <tr><td>Esc</td><td>Закрыть плеер</td><td>Закрывает плеер, если не открыт диалог.</td></tr>
      <tr><td>Ctrl+Del или Alt+Del</td><td>Удалить видео</td><td>Удаляет текущее видео из приложения.</td></tr>
      <tr><td>Ctrl+Shift+Del или Alt+Shift+Del</td><td>Удалить с файлом</td><td>Удаляет текущее видео и файл с диска.</td></tr>
    </tbody></table>
    <h2>Управление мышью</h2>
    <table><thead><tr><th>Действие мышью</th><th>Поведение</th></tr></thead><tbody>
      <tr><td>Левый клик</td><td>Воспроизведение или пауза.</td></tr>
      <tr><td>Двойной клик / средняя кнопка</td><td>Полноэкранный режим.</td></tr>
      <tr><td>Кнопки назад / вперед</td><td>Предыдущее или следующее видео.</td></tr>
      <tr><td>Колесо мыши</td><td>Управление громкостью на видео или таймлайне.</td></tr>
      <tr><td>Alt + колесо</td><td>Переход по меткам.</td></tr>
      <tr><td>Ctrl + колесо</td><td>Точная перемотка.</td></tr>
      <tr><td>Shift + колесо</td><td>Быстрая перемотка.</td></tr>
    </tbody></table>
    <h2>Жесты на сенсорном экране</h2>
    <table><thead><tr><th>Жест</th><th>Поведение</th></tr></thead><tbody>
      <tr><td>Тап</td><td>Воспроизведение или пауза.</td></tr>
      <tr><td>Двойной тап по левой / правой половине</td><td>Перемотка назад или вперёд на 10 секунд.</td></tr>
      <tr><td>Свайп влево / вправо</td><td>Следующее или предыдущее видео в плейлисте.</td></tr>
    </tbody></table>
  `,
  es: `
    <h2>Atajos del reproductor</h2>
    <table><thead><tr><th>Atajo</th><th>Acción</th><th>Descripción</th></tr></thead><tbody>
      <tr><td>Space</td><td>Reproducir / pausa</td><td>Alterna la reproducción.</td></tr>
      <tr><td>X</td><td>Detener</td><td>Detiene la reproducción.</td></tr>
      <tr><td>Z o Alt+Left</td><td>Video anterior</td><td>Cambia al elemento anterior de la lista.</td></tr>
      <tr><td>C o Alt+Right</td><td>Video siguiente</td><td>Cambia al siguiente elemento de la lista.</td></tr>
      <tr><td>Left / Right</td><td>Buscar</td><td>Salta hacia atrás o adelante. Con Shift el paso es mayor.</td></tr>
      <tr><td>Up / Down</td><td>Volumen</td><td>Sube o baja el volumen.</td></tr>
      <tr><td>1 / 2</td><td>Crear marcas</td><td>Crea una marca favorita o marcador en el tiempo actual.</td></tr>
      <tr><td>, / .</td><td>Navegar marcas</td><td>Salta a la marca anterior o siguiente.</td></tr>
      <tr><td>F / M</td><td>Pantalla y sonido</td><td>Alterna pantalla completa o silencio.</td></tr>
      <tr><td>P / I</td><td>Paneles</td><td>Muestra u oculta la lista y el panel de marcas.</td></tr>
      <tr><td>A / Shift+A</td><td>Relación de aspecto</td><td>Cambia la relación de aspecto hacia delante o hacia atrás.</td></tr>
      <tr><td>R / Shift+R</td><td>Girar</td><td>Gira la imagen 90° en sentido horario o antihorario.</td></tr>
      <tr><td>H / V</td><td>Voltear</td><td>Voltea la imagen horizontal o verticalmente.</td></tr>
      <tr><td>+ / -</td><td>Zoom</td><td>Acerca o aleja la imagen (100–400 %). Arrastra con el ratón para mover la imagen ampliada.</td></tr>
      <tr><td>S</td><td>Zoom a un área</td><td>Arrastra un rectángulo sobre la imagen para acercarlo. Esc cancela.</td></tr>
      <tr><td>L</td><td>Repetición A-B</td><td>Una pulsación define el punto A, la segunda el punto B y repite el tramo, la tercera la desactiva. Se restablece al cambiar de vídeo.</td></tr>
      <tr><td>J</td><td>Subtítulos</td><td>Recorre los archivos de subtítulos junto a un vídeo local (.srt, .vtt): primero, siguiente, desactivados.</td></tr>
      <tr><td>[ / ]</td><td>Retraso de subtítulos</td><td>Retrasa o adelanta los subtítulos 0,1 s. El tamaño y el retraso están en el menú de ajustes.</td></tr>
      <tr><td>0</td><td>Restablecer imagen</td><td>Restablece la relación de aspecto, el giro, el volteo, el zoom y los ajustes de color.</td></tr>
      <tr><td>E</td><td>Editar video</td><td>Abre el diálogo de edición de video.</td></tr>
      <tr><td>Esc</td><td>Cerrar reproductor</td><td>Cierra el reproductor si no hay un diálogo abierto.</td></tr>
      <tr><td>Ctrl+Del o Alt+Del</td><td>Eliminar video</td><td>Elimina el video actual de la aplicación.</td></tr>
      <tr><td>Ctrl+Shift+Del o Alt+Shift+Del</td><td>Eliminar con archivo</td><td>Elimina el video y su archivo del disco.</td></tr>
    </tbody></table>
    <h2>Controles del mouse</h2>
    <table><thead><tr><th>Acción del mouse</th><th>Comportamiento</th></tr></thead><tbody>
      <tr><td>Clic izquierdo</td><td>Reproducir o pausar.</td></tr>
      <tr><td>Doble clic / clic central</td><td>Alternar pantalla completa.</td></tr>
      <tr><td>Botones atrás / adelante</td><td>Video anterior o siguiente.</td></tr>
      <tr><td>Rueda del mouse</td><td>Control de volumen en el video o la línea de tiempo.</td></tr>
      <tr><td>Alt + rueda</td><td>Navegar marcas.</td></tr>
      <tr><td>Ctrl + rueda</td><td>Búsqueda precisa.</td></tr>
      <tr><td>Shift + rueda</td><td>Búsqueda rápida.</td></tr>
    </tbody></table>
    <h2>Gestos táctiles</h2>
    <table><thead><tr><th>Gesto</th><th>Comportamiento</th></tr></thead><tbody>
      <tr><td>Toque</td><td>Alterna entre reproducir y pausa.</td></tr>
      <tr><td>Doble toque en la mitad izquierda / derecha</td><td>Retrocede o avanza 10 segundos.</td></tr>
      <tr><td>Deslizar izquierda / derecha</td><td>Vídeo siguiente o anterior de la lista.</td></tr>
    </tbody></table>
  `,
  cn: `
    <h2>播放器快捷键</h2>
    <table><thead><tr><th>快捷键</th><th>操作</th><th>说明</th></tr></thead><tbody>
      <tr><td>Space</td><td>播放 / 暂停</td><td>切换播放状态。</td></tr>
      <tr><td>X</td><td>停止</td><td>停止播放。</td></tr>
      <tr><td>Z 或 Alt+Left</td><td>上一个视频</td><td>切换到播放列表中的上一个项目。</td></tr>
      <tr><td>C 或 Alt+Right</td><td>下一个视频</td><td>切换到播放列表中的下一个项目。</td></tr>
      <tr><td>Left / Right</td><td>跳转</td><td>向后或向前跳转。按住 Shift 步长更大。</td></tr>
      <tr><td>Up / Down</td><td>音量</td><td>增大或减小音量。</td></tr>
      <tr><td>1 / 2</td><td>创建标记</td><td>在当前时间创建收藏标记或书签标记。</td></tr>
      <tr><td>, / .</td><td>导航标记</td><td>跳转到上一个或下一个标记。</td></tr>
      <tr><td>F / M</td><td>显示和声音</td><td>切换全屏或静音。</td></tr>
      <tr><td>P / I</td><td>面板</td><td>显示或隐藏播放列表和标记面板。</td></tr>
      <tr><td>A / Shift+A</td><td>画面比例</td><td>向前或向后切换显示比例。</td></tr>
      <tr><td>R / Shift+R</td><td>旋转</td><td>将画面顺时针或逆时针旋转 90°。</td></tr>
      <tr><td>H / V</td><td>翻转</td><td>水平或垂直翻转画面。</td></tr>
      <tr><td>+ / -</td><td>缩放</td><td>放大或缩小画面（100–400%）。放大后可用鼠标拖动画面。</td></tr>
      <tr><td>S</td><td>缩放到区域</td><td>在画面上拖动矩形以放大该区域。按 Esc 取消。</td></tr>
      <tr><td>L</td><td>A-B 循环</td><td>按一次设置 A 点，再按一次设置 B 点并循环该片段，第三次关闭循环。切换视频时会重置。</td></tr>
      <tr><td>J</td><td>字幕</td><td>在本地视频旁的字幕文件（.srt、.vtt）之间切换：第一个、下一个、关闭。</td></tr>
      <tr><td>[ / ]</td><td>字幕延迟</td><td>将字幕延后或提前 0.1 秒。字号和延迟可在设置菜单中调整。</td></tr>
      <tr><td>0</td><td>重置画面</td><td>重置画面比例、旋转、翻转、缩放和色彩调整。</td></tr>
      <tr><td>E</td><td>编辑视频</td><td>打开视频编辑对话框。</td></tr>
      <tr><td>Esc</td><td>关闭播放器</td><td>在没有打开对话框时关闭播放器。</td></tr>
      <tr><td>Ctrl+Del 或 Alt+Del</td><td>删除视频</td><td>从应用中删除当前视频。</td></tr>
      <tr><td>Ctrl+Shift+Del 或 Alt+Shift+Del</td><td>连同文件删除</td><td>删除当前视频和磁盘上的文件。</td></tr>
    </tbody></table>
    <h2>鼠标控制</h2>
    <table><thead><tr><th>鼠标操作</th><th>行为</th></tr></thead><tbody>
      <tr><td>左键单击</td><td>播放或暂停。</td></tr>
      <tr><td>双击 / 中键单击</td><td>切换全屏。</td></tr>
      <tr><td>后退 / 前进按钮</td><td>上一个或下一个视频。</td></tr>
      <tr><td>滚轮</td><td>在视频或时间轴上控制音量。</td></tr>
      <tr><td>Alt + 滚轮</td><td>导航标记。</td></tr>
      <tr><td>Ctrl + 滚轮</td><td>精细跳转。</td></tr>
      <tr><td>Shift + 滚轮</td><td>快速跳转。</td></tr>
    </tbody></table>
    <h2>触摸手势</h2>
    <table><thead><tr><th>手势</th><th>行为</th></tr></thead><tbody>
      <tr><td>轻点</td><td>播放或暂停。</td></tr>
      <tr><td>双击左半 / 右半区域</td><td>后退或前进 10 秒。</td></tr>
      <tr><td>向左 / 向右滑动</td><td>播放列表中的下一项或上一项。</td></tr>
    </tbody></table>
  `,
  de: `
    <h2>Tastaturkürzel des Players</h2>
    <table><thead><tr><th>Tastenkürzel</th><th>Aktion</th><th>Beschreibung</th></tr></thead><tbody>
      <tr><td>Space</td><td>Wiedergabe/Pause</td><td>Schaltet die Wiedergabe um.</td></tr>
      <tr><td>X</td><td>Stopp</td><td>Stoppt die Wiedergabe.</td></tr>
      <tr><td>Z oder Alt+Left</td><td>Vorheriges Video</td><td>Wechselt zum vorherigen Element der Wiedergabeliste.</td></tr>
      <tr><td>C oder Alt+Right</td><td>Nächstes Video</td><td>Wechselt zum nächsten Element der Wiedergabeliste.</td></tr>
      <tr><td>Left / Right</td><td>Springen</td><td>Springt zurück oder vor. Mit Shift ist der Schritt größer.</td></tr>
      <tr><td>Up / Down</td><td>Lautstärke</td><td>Erhöht oder verringert die Lautstärke.</td></tr>
      <tr><td>1 / 2</td><td>Markierungen erstellen</td><td>Erstellt an der aktuellen Position eine Favoriten- oder Lesezeichenmarkierung.</td></tr>
      <tr><td>, / .</td><td>Markierungen navigieren</td><td>Springt zur vorherigen oder nächsten Markierung.</td></tr>
      <tr><td>F / M</td><td>Anzeige und Ton</td><td>Schaltet Vollbild oder Stummschaltung um.</td></tr>
      <tr><td>P / I</td><td>Panels</td><td>Zeigt die Panels für Wiedergabeliste und Markierungen an oder blendet sie aus.</td></tr>
      <tr><td>A / Shift+A</td><td>Seitenverhältnis</td><td>Schaltet das Anzeigeverhältnis vor oder zurück.</td></tr>
      <tr><td>R / Shift+R</td><td>Drehen</td><td>Dreht das Bild um 90° im oder gegen den Uhrzeigersinn.</td></tr>
      <tr><td>H / V</td><td>Spiegeln</td><td>Spiegelt das Bild horizontal oder vertikal.</td></tr>
      <tr><td>+ / -</td><td>Zoom</td><td>Vergrößert oder verkleinert das Bild (100–400 %). Ein vergrößertes Bild lässt sich mit der Maus verschieben.</td></tr>
      <tr><td>S</td><td>Auf Bereich zoomen</td><td>Rahmen über das Bild ziehen, um hineinzuzoomen. Esc bricht ab.</td></tr>
      <tr><td>L</td><td>A-B-Wiederholung</td><td>Erstes Drücken setzt Punkt A, zweites Punkt B und wiederholt den Abschnitt, drittes beendet die Wiederholung. Wird beim Videowechsel zurückgesetzt.</td></tr>
      <tr><td>J</td><td>Untertitel</td><td>Schaltet durch die Untertitel-Dateien neben einem lokalen Video (.srt, .vtt): erste, nächste, aus.</td></tr>
      <tr><td>[ / ]</td><td>Untertitelverzögerung</td><td>Verschiebt die Untertitel um 0,1 s später oder früher. Größe und Verzögerung stehen im Einstellungsmenü.</td></tr>
      <tr><td>0</td><td>Bild zurücksetzen</td><td>Setzt Seitenverhältnis, Drehung, Spiegelung, Zoom und Farbanpassungen zurück.</td></tr>
      <tr><td>E</td><td>Video bearbeiten</td><td>Öffnet den Dialog zum Bearbeiten des Videos.</td></tr>
      <tr><td>Esc</td><td>Player schließen</td><td>Schließt den Player, wenn kein Dialog geöffnet ist.</td></tr>
      <tr><td>Ctrl+Del oder Alt+Del</td><td>Video löschen</td><td>Löscht das aktuelle Video aus der App.</td></tr>
      <tr><td>Ctrl+Shift+Del oder Alt+Shift+Del</td><td>Mit Datei löschen</td><td>Löscht das aktuelle Video und seine Datei vom Datenträger.</td></tr>
    </tbody></table>
    <h2>Maussteuerung</h2>
    <table><thead><tr><th>Mausaktion</th><th>Verhalten</th></tr></thead><tbody>
      <tr><td>Linksklick</td><td>Schaltet Wiedergabe oder Pause um.</td></tr>
      <tr><td>Doppelklick / Mittelklick</td><td>Schaltet den Vollbildmodus um.</td></tr>
      <tr><td>Zurück- / Vorwärts-Maustasten</td><td>Vorheriges oder nächstes Video.</td></tr>
      <tr><td>Mausrad</td><td>Steuert die Lautstärke über dem Video oder der Zeitleiste.</td></tr>
      <tr><td>Alt + Mausrad</td><td>Navigiert zwischen Markierungen.</td></tr>
      <tr><td>Ctrl + Mausrad</td><td>Feine Sprunganpassung.</td></tr>
      <tr><td>Shift + Mausrad</td><td>Grobe Sprunganpassung.</td></tr>
    </tbody></table>
    <h2>Touch-Gesten</h2>
    <table><thead><tr><th>Geste</th><th>Verhalten</th></tr></thead><tbody>
      <tr><td>Tippen</td><td>Wiedergabe oder Pause umschalten.</td></tr>
      <tr><td>Doppeltippen linke / rechte Hälfte</td><td>10 Sekunden zurück oder vor.</td></tr>
      <tr><td>Wischen nach links / rechts</td><td>Nächstes oder vorheriges Playlist-Element.</td></tr>
    </tbody></table>
  `,
  ja: `
    <h2>プレーヤーのショートカットキー</h2>
    <table><thead><tr><th>ショートカットキー</th><th>操作</th><th>説明</th></tr></thead><tbody>
      <tr><td>Space</td><td>再生 / 一時停止</td><td>再生を切り替えます。</td></tr>
      <tr><td>X</td><td>停止</td><td>再生を停止します。</td></tr>
      <tr><td>Z or Alt+Left</td><td>前の動画</td><td>プレイリストの前の項目に切り替えます。</td></tr>
      <tr><td>C or Alt+Right</td><td>次の動画</td><td>プレイリストの次の項目に切り替えます。</td></tr>
      <tr><td>Left / Right</td><td>シーク</td><td>前後に移動します。Shift を押すと移動幅が大きくなります。</td></tr>
      <tr><td>Up / Down</td><td>音量</td><td>音量を上げ下げします。</td></tr>
      <tr><td>1 / 2</td><td>マークを作成</td><td>現在時刻にお気に入りまたはブックマークのマークを作成します。</td></tr>
      <tr><td>, / .</td><td>マークを移動</td><td>前または次のマークに移動します。</td></tr>
      <tr><td>F / M</td><td>表示と音声</td><td>フルスクリーンまたはミュートを切り替えます。</td></tr>
      <tr><td>P / I</td><td>パネル</td><td>プレイリストとマークのパネルを表示または非表示にします。</td></tr>
      <tr><td>A / Shift+A</td><td>アスペクト比</td><td>表示のアスペクト比を順方向または逆方向に切り替えます。</td></tr>
      <tr><td>R / Shift+R</td><td>回転</td><td>映像を時計回りまたは反時計回りに90°回転します。</td></tr>
      <tr><td>H / V</td><td>反転</td><td>映像を左右または上下に反転します。</td></tr>
      <tr><td>+ / -</td><td>ズーム</td><td>映像を拡大・縮小します（100〜400%）。拡大中はマウスのドラッグで移動できます。</td></tr>
      <tr><td>S</td><td>範囲を拡大</td><td>映像上をドラッグして範囲を選択し、拡大します。Escでキャンセルします。</td></tr>
      <tr><td>L</td><td>A-B リピート</td><td>1回目でA点、2回目でB点を設定して区間をリピート、3回目で解除します。別の動画に切り替わるとリセットされます。</td></tr>
      <tr><td>J</td><td>字幕</td><td>ローカル動画の隣にある字幕ファイル（.srt、.vtt）を順に切り替えます：最初、次、オフ。</td></tr>
      <tr><td>[ / ]</td><td>字幕の遅延</td><td>字幕を0.1秒ずつ遅らせる/早めます。サイズと遅延は設定メニューにあります。</td></tr>
      <tr><td>0</td><td>映像をリセット</td><td>アスペクト比、回転、反転、ズーム、色調整をリセットします。</td></tr>
      <tr><td>E</td><td>動画を編集</td><td>動画編集ダイアログを開きます。</td></tr>
      <tr><td>Esc</td><td>プレーヤーを閉じる</td><td>ダイアログが開いていない場合にプレーヤーを閉じます。</td></tr>
      <tr><td>Ctrl+Del or Alt+Del</td><td>動画を削除</td><td>アプリから現在の動画を削除します。</td></tr>
      <tr><td>Ctrl+Shift+Del or Alt+Shift+Del</td><td>ファイルごと削除</td><td>現在の動画とそのファイルをディスクから削除します。</td></tr>
    </tbody></table>
    <h2>マウス操作</h2>
    <table><thead><tr><th>マウス操作</th><th>動作</th></tr></thead><tbody>
      <tr><td>左クリック</td><td>再生または一時停止を切り替えます。</td></tr>
      <tr><td>ダブルクリック / 中クリック</td><td>フルスクリーンを切り替えます。</td></tr>
      <tr><td>戻る / 進むマウスボタン</td><td>前または次の動画に移動します。</td></tr>
      <tr><td>ホイールスクロール</td><td>動画またはタイムライン上で音量を調整します。</td></tr>
      <tr><td>Alt + ホイール</td><td>マークを移動します。</td></tr>
      <tr><td>Ctrl + ホイール</td><td>細かくシークします。</td></tr>
      <tr><td>Shift + ホイール</td><td>大きくシークします。</td></tr>
    </tbody></table>
    <h2>タッチジェスチャー</h2>
    <table><thead><tr><th>ジェスチャー</th><th>動作</th></tr></thead><tbody>
      <tr><td>タップ</td><td>再生 / 一時停止を切り替え。</td></tr>
      <tr><td>左半分 / 右半分をダブルタップ</td><td>10 秒戻す / 進める。</td></tr>
      <tr><td>左 / 右にスワイプ</td><td>プレイリストの次 / 前の項目。</td></tr>
    </tbody></table>
  `,
}

export const documentationTranslations = {
  en: {
    app: { name: 'Application', content: `<p>MediaChips is a local media catalog. It stores your database locally, works through a browser interface, and can stream media from the local server address shown on the home page.</p><p>The app is built around media files, custom metadata fields, tag values, filters, playlists and the built-in video player.</p>` },
    'app.first_launch': { name: 'First launch', content: `<p>A good first setup is:</p><ol><li>Read the short <b>Welcome</b> dialog (shown once).</li><li>On an empty library, choose a <b>library folder</b> — files are imported, then that folder is watched for new files.</li><li>After import, use <b>Enhance added files</b> for path tags and preview grids.</li><li>Optionally open <b>Settings → Plugins</b> for scrapers and integrations.</li></ol><p>Each new empty database shows the choose-folder prompt again; Welcome does not repeat.</p>` },
    'app.core_concepts': { name: 'Core concepts', content: `<p><b>Media</b> are files in the library. <b>Media types</b> define which extensions belong together.</p><p><b>Custom metadata</b> defines the data model. A <b>metadata field</b> is the definition, and a <b>metadata value</b> is what you fill for a specific media file or tag.</p><p>A field of the <b>Tag category</b> type creates a tag category. Its tags can be assigned to media and to other tags.</p>` },
    ui: { name: 'User interface', content: `<p>The interface is organized around the navigation menu, app bar, sticky <b>control deck</b> on items pages, filters drawer and optional tabs. On desktop, media and tag pages use a three-panel <b>browser layout</b> (sidebar, grid, Inspector). Most actions are available from the app bar, control deck or item context menus.</p>` },
    'ui.menu': { name: 'Menu', content: `<p>The navigation menu is grouped into <b>Library</b> (Home, media types, optional Playlists and Markers), <b>Tags</b> (tag categories; hidden ones are under a spoiler) and <b>System</b> (Settings).</p><p>Media type links open media pages. Tag category links open pages with tag values from fields of the Tag category type. Visibility of Playlists and Markers in the menu is controlled in <b>Settings → Appearance</b>.</p>` },
    'ui.useToolbarStore': { name: 'Toolbar', content: `<p>The app bar changes depending on the current page. On media and tag pages it keeps <b>add</b>, <b>select</b>, <b>tabs</b> and <b>random</b> actions.</p><p>Sort, appearance and filters for items pages live in the sticky <b>control deck</b> under the app bar. The appearance panel changes card size, gap, view mode and <b>items per page</b> (25, 50, 75, 99 or ∞ for infinite scroll) for the current page.</p>` },
    'ui.control_deck': { name: 'Items control deck', content: `<p>Every media and tag items page has a sticky <b>control deck</b> under the app bar. It shows the page title, item count, sort, group-by, edit pinned fields, appearance and filters. The deck stays visible while you scroll.</p><p>Sort and group-by open as full fields on desktop. On phones they collapse to icon buttons so the deck stays on one row. Appearance changes card size, gap, view mode and items per page. Filters expand inside the deck.</p>` },
    'ui.browser_layout': { name: 'Browser layout', content: `<p>On desktop, media and tag pages always use a three-panel browser layout: left sidebar (library and tags), center grid, and right <b>Inspector</b>. Click a card to inspect it; double-click to open editing. The classic layout toggle was removed.</p><p>Collapse or expand the sidebar and inspector with their panel buttons. The tags sidebar supports search, expand/collapse categories, and creating a tag from the search query.</p>` },
    'ui.edit_dialogs': { name: 'Edit dialogs', content: `<p>Media and tag edit dialogs use a compact header and denser controls. The left media panel shows the thumbnail or video preview with edit actions underneath.</p><p>The overview block (file or tag info, dates, path, completion) can collapse to a single summary row. Use <b>Settings → Appearance → Detailed overview in editing dialog</b>, or toggle it from the overview header. Related options: meta field icons and mixed tags input in the same Appearance section.</p>` },
    'ui.tabs': { name: 'Tabs', content: `<p>Tabs let you keep important media, tag and filtered pages open. Use the tab button on the toolbar to save the current page state and return to it later.</p>` },
    'ui.filters': { name: 'Filters', content: `<p>The filter drawer lets you combine conditions for file data, built-in fields, pinned metadata fields and tag values. Filters can be enabled, disabled, removed, saved and loaded. Tag conditions can use the <b>only</b> mode to require an exclusive match.</p><p>On media pages the duplicate finder can temporarily replace regular filters and show likely duplicate files (by fingerprint for most media, by path for images).</p><p>With <b>Local AI</b> enabled, use <b>AI help</b> in Advanced/Full filters to turn a short natural-language request into filter rows. See <b>AI help for filters</b>.</p>` },
    'ui.filters.local_ai': { name: 'AI help for filters', content: `<p><b>AI help</b> turns a short request into concrete filter rows. It stays on this computer — no cloud APIs.</p><h3>Before you start</h3><ol><li>Open <b>Settings → Media processing → Local AI</b>.</li><li>Enable Local AI and download the model once (~1 GB).</li><li>Wait until the status is downloaded or loaded.</li></ol><p>Until the model is ready, the <b>AI help</b> button stays inactive.</p><h3>In the filters panel</h3><ol><li>Open filters in <b>Full</b> mode.</li><li>Type a goal, for example <code>rating &gt; 4</code>, <code>favorite</code>, <code>not watched month</code>, <code>1080p</code>, or <code>Tags: name</code>.</li><li>Click <b>AI help</b>, review the suggested filters, then <b>Apply</b>.</li><li>Click the main <b>Apply</b> on the filters panel to run them on the library.</li></ol><p>Pinned meta fields work by name (<code>Girls: Lara</code>). Tag names are resolved to IDs when you apply. Unknown fields or tags are skipped. For setup details, see <b>Settings → Local AI</b>.</p>` },
    'ui.selection': { name: 'Selection mode', content: `<p>Selection mode is used for bulk actions. Select multiple media files or tags, then use the app bar actions to edit metadata values, organize by tag, or perform other batch operations.</p>` },
    media: { name: 'Media library', content: `<p>Media pages show files of the selected media type. The page supports pagination or infinite scroll (∞ in items per page), filters, sorting, card customization, drag-and-drop adding and quick actions.</p>` },
    'media.adding': { name: 'Adding media', content: `<p>Add media from the app bar on a media page. In Electron you can choose folders directly; in the browser you can paste paths.</p><p>The add dialog supports duplicate checking, excluded paths and optional tag parsing from file paths. Adding starts a background task, visible in the task list.</p><p>When files finish importing, the result dialog can show <b>Enhance added files</b>. The primary <b>Enhance now</b> action safely adds path tags, 3×3 preview grids (~9× better scene matching than a single thumb), and a visual-search (CLIP) index — without moving files. Open <b>More options</b> for faces, chapters, neighbor tags, organize-by-tag, scrape, or <b>Do everything possible</b>. Use the help icon next to each checkbox for details.</p>` },
    'media.adding.neighbor_tags': { name: 'Tags from similar media', content: `<p>Suggests tags from visually similar items already in the library (by visual hash / fingerprint neighbors).</p><p>High-confidence overlaps can be applied automatically; weaker suggestions stay for review in the import result dialog. Works best after similar videos already have good tags.</p>` },
    'media.adding.blind_faces': { name: 'Unknown face tags', content: `<p>After face detection, groups of similar unlabeled faces can become new Person tags (<code>Person 1</code>, <code>Person 2</code>, …) and be applied to the video.</p><p>Requires a people category in <b>Settings → Maintenance → Face recognition</b>. Rename those tags later on the tag page; enroll photos if you want future matches to reuse them.</p>` },
    'media.adding.chapters': { name: 'Auto chapters', content: `<p>Detects scene cuts (and related cues such as silence/titles when available) with ffmpeg and saves them as timeline chapter marks.</p><p>Chapter names describe the scene when the CLIP visual model is available (labels from a frame inside each chapter); otherwise they use Opening / Chapter N / Ending with a timestamp — not the file name. Local AI can polish titles when enabled.</p><p>Existing auto chapters are skipped unless you regenerate. Manual bookmarks and tagged marks are never removed. You can also run this later from <b>Settings → Media processing</b>.</p>` },
    'media.adding.organize': { name: 'Organize into tag folders', content: `<p>Moves the files you just added into folders under a chosen root, using your last <b>Organize by tag</b> structure (category order and naming).</p><p>Confirm the root carefully — files are moved on disk and media paths are updated. You can also organize any selection later from the app bar in selection mode.</p>` },
    'media.parser': { name: 'Path tag parser', content: `<p>When tag parsing is enabled, the app splits folder and file names by spaces, commas, underscores, dashes, dots, and parentheses, then compares phrases with tag names and synonyms.</p><p>If a match is found, the tag is assigned to the media file. Longer tag names are preferred over shorter prefixes in the same category.</p><p>The optional local neural parser is used only to suggest new tags from paths, not to assign existing tags automatically.</p><p>Parser options are configured in the settings of the metadata field used as the tag category.</p><p>In the import result dialog, <b>Auto-tag from paths</b> runs the same parser for the files you just added.</p>` },
    'media.adding.visual_search': { name: 'Visual search index', content: `<p>Builds a local CLIP embedding index for videos so you can use <b>Find scene</b>, semantically similar search, and related visual tools.</p><p>In the import result dialog, enable <b>Prepare search by scene description</b> under Enhance. The CLIP model downloads once (~150 MB) after confirmation and stays on this computer.</p><p>You can also backfill the index later from <b>Settings → Maintenance → Search by meaning</b>. Indexing does not create tags from frames.</p>` },
    'media.face_recognition': { name: 'Face recognition', content: `<p>Face recognition finds faces in videos and can attach people tags automatically. Everything runs locally. The SCRFD detection model (~16 MB) and InsightFace R50 recognition model (~170 MB) download once from settings or on first detect/enroll/match, only after you confirm the download.</p><h3>One-time setup</h3><ol><li>Open <b>Settings → Maintenance → Face recognition</b>.</li><li>Choose a <b>people</b> tag category — any category that stores people with face photos. Each person you want recognized needs a photo on their tag page (_main or _avatar).</li><li>Click <b>Remember faces from photos</b> so the app learns those people.</li><li>Click <b>Find faces in videos</b>. With default settings, matching runs right after detection and applies people tags.</li></ol><h3>Everyday use</h3><p>After setup you do not need the full wizard every time:</p><ul><li>Right-click a video → <b>Detect faces</b> to scan that video and open the review dialog</li><li>Or use the option in the import result dialog</li><li>Or run a library scan again from Settings</li></ul><p>Library scans store face embeddings for matching, not a crop gallery. Crop previews are generated only for the video you are reviewing.</p><p>When you add new people with photos, run <b>Remember faces from photos</b> again (or rebuild the face library), then detect/match.</p><h3>Tips</h3><ul><li>Keep <b>Match right after finding faces</b> and <b>Auto-apply tags</b> on for the simplest workflow.</li><li>If false matches appear, raise confidence in Advanced options or use <b>Suggest only</b>.</li><li>Step 5 (manual match) is only needed if auto-match is off or you want to re-match existing faces.</li></ul>` },
    'media.view': { name: 'View and sorting', content: `<p>Use sorting to order media by name, file path, date, rating, built-in fields or pinned metadata fields. Sort, group-by, appearance and filters are on the sticky <b>control deck</b> under the app bar; on phones, sort and group-by collapse to icon buttons.</p><p>The appearance panel controls card size, gap, display mode and items per page. Video pages can use card, line, wide-image or masonry views depending on settings.</p>` },
    'media.file_paths': { name: 'File paths', content: `<p>Each media file stores a path, extension, file name and generated preview data. If files are moved on disk, use file path editing tools instead of re-importing the library.</p><p>The bulk path editing tool can search for a path segment and replace it in many media records at once.</p>` },
    tags: { name: 'Tags', content: `<p>Tags are values inside metadata fields of the Tag category type. Tags can be assigned to media files and to other tags, which makes it possible to build relationships such as performer → country or movie → actor.</p>` },
    'tags.categories': { name: 'Tag categories', content: `<p>A tag category is created by a metadata field of the Tag category type. Category settings control whether it is visible in navigation, whether it has built-in fields such as rating or favorite, and which child fields are pinned to its tag pages.</p><p>You do not need a separate <b>Marks in player</b> option — any tag from any category can be used for player marks.</p>` },
    'tags.tag_page': { name: 'Tag page', content: `<p>A tag page shows one tag value and the media linked to it. If child metadata fields are pinned, the tag can also have its own images, color, rating, notes or other values.</p>` },
    'tags.session_focus': { name: 'Tag tray', content: `<p><b>Tag tray</b> (session focus) holds a set of tags for the current browser session so you can tag media faster without searching for the same tags again. A bottom tray appears over the media/tags/folders grid while it has tags. On the folders page it shares one dock with the file selection buffer.</p><h3>Add tags to the tray</h3><ul><li>Right-click a tag card → <b>Add to session focus</b></li><li>On a tag page, use the tray action in the toolbar</li><li>Right-click a pinned tag chip on a media card → <b>Add to session focus</b></li><li>Drag a tag card or chip onto the tray</li></ul><p>Remove one chip with its close button, or clear the whole tray.</p><h3>Tray</h3><ul><li>Chips overflow with +N when the bar is full</li><li>Click a chip to open that tag’s page; drag a chip onto a media card to add it (or onto a tag card to nest it)</li><li><b>Has all</b> opens media that already have every tray tag</li><li><b>Has none</b> opens media that have none of the tray tags</li><li>Apply all adds every tray tag to the selected or focused cards</li></ul><h3>Shortcuts</h3><p><kbd>T</kbd> applies the whole tray to the focused or selected cards. <kbd>Shift+T</kbd> removes those tags. These keys do not run while Review mode is open (Q–O stay review tag slots). With an empty tray, T still focuses sidebar tag search.</p><p>The tray is stored only for the current session (not as a permanent setting).</p>` },
    meta: { name: 'Custom metadata', content: `<p>Custom metadata is the app data model. Create fields for the information you want to store: text, numbers, dates, ratings, checkboxes or selectable tag values.</p><p>Fields are definitions. Values are filled later on media cards, edit dialogs or tag pages.</p>` },
    'meta.assign': { name: 'Pin metadata fields', content: `<p>Pinning (attaching) metadata fields decides where a field definition becomes available for filling values.</p><p>The main place to manage pinning is <b>Settings → Library & tags → Fields for media and tags</b>. Switch between <b>Media types</b> and <b>Tag categories</b>, select an item in the list and drag fields to pin or unpin them.</p><h3>Pin to media types</h3><p>Attach a field to one or more media types, for example Video. After pinning, the field appears on media cards, in the media edit dialog, filters and sorting.</p><p>Configure this in the metadata field edit dialog under <b>Pinned</b>, or in <b>Settings → Library & tags → Media types</b> when editing a media type.</p><h3>Pin to tag categories</h3><p>Only fields of the <b>Tag category</b> type can have child fields pinned to their tag category. A child field such as Country or Birthday pinned to the Performer category appears on every performer tag page and in the tag edit dialog.</p><p>Open the Tag category field for editing and use the <b>Child fields</b> tab in the <b>Pinned</b> section, or use <b>Settings → Library & tags → Fields for media and tags</b> with the <b>Tag categories</b> view.</p><p><b>Important:</b> removing a pin from a media type or tag category also deletes all stored values for that field on affected media files or tags.</p>` },
    meta_types: { name: 'Field types', content: `<p>The field type controls how values are edited, displayed, filtered and sorted. Choose the smallest type that matches the data you need.</p>` },
    'meta_types.tags': { name: 'Tag category', content: `<p>Here you create and configure a tag category. A page for this category appears in the navigation menu — add the tags themselves on that page. Use it for genres, people, countries, studios, colors or any reusable classification.</p><p>Tags from this category can be attached to player marks without enabling a special marks option.</p>` },
    'meta_types.string': { name: 'Text', content: `<p>Text fields store descriptions, notes and free-form values. The editor starts as one line and grows with the text (same pattern as bookmarks). They are useful when the value is not reused as a tag.</p>` },
    'meta_types.number': { name: 'Number', content: `<p>Number fields store counts, sizes, scores or any numeric data. They can be used in filters and sorting.</p>` },
    'meta_types.boolean': { name: 'Checkbox', content: `<p>Checkbox fields store yes/no values. Use them for flags that are independent from favorites or bookmarks.</p>` },
    'meta_types.rating': { name: 'Rating', content: `<p>Rating is a numeric field displayed as stars or another icon. Configure max value, color, icon and half steps in field settings.</p>` },
    'meta_types.date': { name: 'Date', content: `<p>Date fields store dates such as release date, birthday, last watched date or archive date. They work well with date filters.</p>` },
    playlists: { name: 'Playlists', content: `<p>MediaChips supports two playlist types on the Playlists page:</p><ul><li><b>Smart playlists</b> follow saved filter rules and update automatically when your library changes.</li><li><b>My playlists</b> store a fixed, manually ordered list of videos you choose yourself.</li></ul>` },
    'playlists.smart': { name: 'Smart playlists', content: `<p>Smart playlists are dynamic playback queues based on saved filter criteria. They are not fixed lists: every video that matches the saved filters is included, and the count updates as you add, edit or remove media.</p><h3>How to create a smart playlist</h3><ol><li>Open a <b>video</b> media page.</li><li>Open the filter drawer and add the conditions you need: tags, rating, favorites, file data, pinned metadata fields and more.</li><li>Apply the filters and make sure the result looks correct.</li><li>Click <b>Save</b> in the filter drawer, enter a name and confirm.</li><li>The saved filter appears on the Playlists page under <b>Smart playlists</b>.</li></ol><h3>Playback</h3><p>Click a smart playlist card or the play button in the list row. Playback starts with the first matching video and then loads the full filtered queue into the player. Use the player playlist panel for previous/next navigation.</p><h3>Updating criteria</h3><p>To change which videos are included, open the video media page, load the saved filter from the filter chips, adjust conditions and save again. Saved filters with the same name on the video media type continue to appear as smart playlists.</p>` },
    'playlists.manual': { name: 'Manual playlists', content: `<p>Manual playlists are saved playback queues you build yourself. Use <b>Add New Playlist</b> to create one, then add videos from context menus on media cards.</p><p>A playlist card shows thumbnails from its first videos. Click the thumbnails to start playback from the first item, or click the playlist name to edit the list, rename it or export it. The player uses the playlist for previous/next navigation.</p>` },
    markers: { name: 'Markers', content: `<p>Markers are moments saved from videos. The Markers page collects them across the library and shows them as cards with infinite scroll.</p><p>In the player you can create a favorite, a bookmark (including chapters), or attach <b>any tag from any category</b>. Return to them later from this page or from the player marks panel.</p>` },
    'markers.suggested_moments': { name: 'Find similar moments', content: `<p>Mark a few examples with a tag, then use <b>Find similar moments</b> on that tag’s page to find visually similar scenes across your library. This saves you from scrubbing through each video by hand. Search uses the CLIP model and indexed video previews.</p><p>Open a thumbnail to inspect the frame or click the timestamp to watch the scene. The clock with a checkmark identifies a frame at the exact timestamp. The picture icon identifies a video thumbnail whose frame time may differ.</p><p>Confirm a match to create a marker with the same tag. Confirmed markers can serve as examples for later searches. Reject a mismatch to remove it from the list and lower the ranking of similar frames in future results.</p>` },
    player: { name: 'Video Player', content: `<p>The built-in player supports playback controls, playlists, marks, thumbnails, metadata editing and deletion actions. It is optimized for working with video files inside the catalog, not just watching them.</p>` },
    'player.formats': { name: 'Supported formats', content: `<p>The player uses the browser engine for direct playback of compatible files such as MP4 (H.264 + AAC) and WebM (VP8/VP9 + Opus).</p><p>The player tries the original first, including HEVC and MKV when the browser and OS support them. With <strong>Transcode unsupported formats</strong> enabled, decoding failures or an unsupported audio track can fall back to live FFmpeg conversion. Disabling this setting still allows original playback. Live transcoding does not save a full video copy; older disk-cache files are removed automatically to the configured limit (5 GB per library by default).</p><p><strong>Important:</strong> live transcoding uses significant CPU. If direct playback fails, a card hover preview can try the converted stream once when transcoding is enabled. For formats that cannot be previewed, open the built-in player.</p><h3>Recommended direct formats</h3><ul><li>MP4 with H.264 video and AAC audio.</li><li>WebM with VP8/VP9 video and Opus audio.</li></ul>` },
    'player.hotkeys': { name: 'Player hotkeys', content: playerHotkeys.en },
    'player.marks_playlists': { name: 'Marks and playlists', content: `<p>The player can show the current playlist and the marks panel. Use marks to save important moments — favorites, bookmarks/chapters, or a mark linked to any tag — and playlists to control playback sequence.</p><p>Current frame can be saved as a thumbnail, and metadata values can be edited without leaving the player.</p>` },
    sets: { name: 'Settings', content: `<p>Settings are organized into tabs: General, Appearance, Library, Files, Database, Plugins and About. Video player and preview options live under General. Adult scrapers appear under Plugins when the Adult plugin is enabled.</p>` },
    'settings.general': { name: 'General', content: `<p>General settings control language, browser/LAN access, default filter behavior, view counting, tray behavior, password protection, the built-in video player, video card previews and optional Local AI. The local server address shown on the home page can be copied for access from another device.</p><p>Enable LAN access to open the catalog from phones on the same network; in a browser you can also install MediaChips as a PWA (Add to Home Screen).</p>` },
    'settings.general.app': { name: 'App & network', content: `<p>Under <b>Settings → General</b> you control LAN access, the local server URL shown for other devices, and can install MediaChips as a PWA.</p><p>See also <b>LAN phone access</b> and <b>Install as app (PWA)</b>.</p>` },
    'settings.general.lan_phone': { name: 'LAN phone access', content: `<p>Enable <b>Allow LAN access</b> in <b>Settings → General</b> to open the catalog from phones on the same network. Copy the local server URL from the home page or General settings into the phone browser.</p><p>With LAN access on, the home page shows phone hints: install/add to Home Screen. If the installed shell looks outdated, hard-refresh the page (or clear the site data / reinstall the PWA) on the phone.</p>` },
    'settings.general.pwa_install': { name: 'Install as app (PWA)', content: `<p>In a browser (not the desktop Electron app), MediaChips can register as a Progressive Web App. Use <b>Install app</b> when the browser offers it, or the browser menu → Add to Home Screen.</p><p>Install usually needs HTTPS (or a reverse proxy). If the phone is stuck on an old UI shell after an update, hard-refresh the page or clear the site data / reinstall the PWA.</p>` },
    'settings.general.locale': { name: 'Language', content: `<p>Choose the interface language in <b>Settings → General</b>. The change applies across the app UI and built-in help where translations exist.</p>` },
    'settings.general.login': { name: 'Password protection', content: `<p>Optional password lock for the app and browser UI. When enabled, opening MediaChips requires the password you set here.</p>` },
    'settings.general.player': { name: 'Video player', content: `<p>Built-in player options live under <b>Settings → Viewing</b>: system player, separate window, restore position, transcoding and related controls.</p><p>See also <b>Supported formats</b> and <b>Player hotkeys</b>.</p>` },
    'settings.general.local_ai': { name: 'Local AI', content: `<p>Local AI is an optional on-device assistant (Qwen2.5 1.5B, about 1 GB). It answers in the interface language, uses built-in documentation for how-to questions, and never calls cloud AI services.</p><h3>Setup</h3><ol><li>Open <b>Settings → Media processing → Local AI</b>.</li><li>Turn on <b>Enable Local AI</b>.</li><li>Click <b>Download model</b> and wait until the status is ready.</li></ol><p>Loading the model uses roughly 2–3 GB of RAM.</p><h3>Where to use it</h3><ul><li><b>Chat</b> — Help menu → Local AI, or <b>Open chat</b> in settings after the model is ready.</li><li><b>Filters</b> — type a goal and use <b>AI help</b>, then apply suggested filter rows.</li><li><b>Regex builder</b> — ask for a pattern, then apply or discard the suggestion.</li><li><b>Metadata assist</b> — optional help where the Local AI panel is shown.</li></ul><p>If <b>AI help</b> is grayed out, the model is not enabled or not downloaded yet.</p>` },
    'settings.appearance': { name: 'Appearance', content: `<p>Appearance settings control dark mode, theme colors, cards, page layout (including Playlists/Markers in navigation and saved-filter chips), the <b>detailed overview in editing dialog</b> toggle, pagination visible pages and SFW mode. Page-level appearance such as card size and items per page can also be changed from the control deck on media and tag pages.</p>` },
    'settings.appearance.theme': { name: 'Dark mode', content: `<p>Choose light, dark or system theme under <b>Settings → Appearance</b>. System follows the OS preference.</p>` },
    'settings.appearance.colors': { name: 'Theme colors', content: `<p>Set primary and secondary accent colors for the interface in <b>Settings → Appearance</b>.</p>` },
    'settings.appearance.cards': { name: 'Cards', content: `<p>Card density and which fields appear on media and tag cards. Configure defaults under <b>Settings → Appearance</b>; per-page card size is also available from the control deck.</p>` },
    'settings.appearance.page': { name: 'Page layout', content: `<p>Page layout options under <b>Settings → Appearance</b>:</p><ul><li><b>Saved filter sets</b> — show quick-apply chips under the page heading.</li><li><b>Quick action button</b> — floating button with actions from the app bar.</li><li><b>Metadata field icons</b> in the editing dialog.</li><li><b>Detailed overview in editing dialog</b> — whether the overview starts expanded.</li><li><b>Combined tags field</b> — one tags input instead of a field per category.</li><li><b>Icons in filter chips</b>.</li><li><b>Gap size</b> between items (XS–XL).</li><li><b>Visible pages</b> in pagination (5–15).</li></ul>` },
    'settings.appearance.editing_overview': { name: 'Editing dialog overview', content: `<p>Controls whether the overview panel in media/tag edit dialogs starts expanded. When collapsed, you see a short summary and fill progress; expand to show full stats, dates and file path.</p><p>Find the switch in <b>Settings → Appearance → Page layout</b>. Changing it from any edit dialog updates the global preference for all editing dialogs.</p>` },
    'settings.appearance.sfw': { name: 'SFW mode', content: `<p>SFW mode hides or blurs sensitive thumbnails for safer viewing in shared or public environments. Find it under <b>Settings → General</b>.</p>` },
    'settings.video': { name: 'Video', content: `<p>Player and card preview options are under <b>Settings → General</b>: system player, separate window, playback position restore, static thumbnails, hover playback, live transcoding and related options.</p>` },
    'settings.library': { name: 'Library', content: `<p>Library settings define how the catalog is structured: custom metadata fields, media types, field pinning and quick tags from paths.</p>` },
    'media.types': { name: 'Media types', content: `<p>Media types group files by extension and decide which metadata fields are available on their media pages. The Video type is the main supported type.</p><p>Open a media type to change pinned metadata fields and navigation visibility.</p>` },
    'settings.files': { name: 'Files', content: `<p>File settings manage bulk path editing and watched folders. Fingerprint backfill, missing-file recovery and generated preview tools are under <b>Settings → Sources & import</b>.</p>` },
    'sets.tools.quick_tags': { name: 'Quick tags', content: `<p>Quick tags analyzes common words from file paths and helps create tag values faster. It is useful after importing a library with meaningful folder or file names.</p>` },
    'settings.library.parse_tags': { name: 'Parse library tags', content: `<p>Tools under <b>Settings → Library & tags</b> to parse tags from file and folder paths across the library. Useful after importing media with meaningful path names.</p>` },
    'sets.tools.bulk_paths': { name: 'Bulk path editing', content: `<p>Bulk path editing searches media records by a path fragment and previews the replacement before applying it. Use it after moving a folder or changing a drive path.</p>` },
    'settings.files.folder_tags': { name: 'Folder tags', content: `<p>Assign tags based on folder structure when adding media. Configure under <b>Settings → Library & tags</b>.</p>` },
    'sets.tools.watched_folders': { name: 'Watched folders', content: `<p>Watched folders automatically scan configured folders and add new files. Scanning can be slow on large folders, so configure only the folders you really want to watch.</p><p>Watch for changes in the folder. New and lost files will be shown. May work slowly on weak processors and slow storage media with a large number of files.</p><h3>How are watched folders different from folder browsing?</h3><p>Watched folders are checked for new and lost files. The Folders page and folder pickers work separately: they open only the locations available to MediaChips. Adding a watched folder does not change those locations.</p><p>The locations available for browsing depend on your device and configuration. You can see the current list on the Folders page and in folder picker windows.</p><p>In Docker, these are the folders mounted under <code>/media</code> or listed in <code>MEDIA_CHIPS_MEDIA_ROOTS</code>.</p>` },
    'settings.files.content_hash': { name: 'Dedup fingerprints', content: `<p>See <b>Database → Dedup fingerprints</b>. All media use OpenSubtitles oshash for duplicate detection.</p>` },
    'database.fingerprint': { name: 'Dedup fingerprints', content: `<p>Fingerprint backfill fills OpenSubtitles oshash values used for duplicate detection. Oshash is fast: it only reads small chunks from the start and end of each file. New files usually get fingerprints on import; run the backfill for older media. Fingerprints are also used for scene matching and moved-file recovery.</p>` },
    'database.video_codec': { name: 'Video codec backfill', content: `<p>Scans videos to store codec metadata used by filters and player decisions. Run from <b>Settings → Maintenance</b> for older media that lack codec info.</p>` },
    'settings.files.find_missing': { name: "Restore paths of moved files", content: `<p>Scans folders on connected drives to find files that match media with broken paths in the database. Strong matches use oshash; size matches require the filename to match as well.</p>` },
    'settings.files.generated_previews': { name: 'Generated previews', content: `<p>Generate or clear preview thumbnails, grids and marker images stored on disk for videos in the database. Generation runs as background tasks. Image thumbnail generation and clearing tools are also under <b>Settings → Maintenance</b>.</p><p>For videos, prefer 3×3 contact-sheet <b>grids</b> over a single thumb: CLIP indexes each tile, giving about 9× more scene samples for Find scene, semantically similar, and similar radio.</p>` },
    'settings.files.image_thumbs': { name: 'Image thumbnails', content: `<p>Generate thumbnails for image media types. Generation runs as a background task from <b>Settings → Maintenance</b>.</p>` },
    'settings.files.detect_faces': { name: 'Face recognition', content: `<p>Entry point under <b>Settings → Maintenance</b> for face detection and matching. See the full <b>Face recognition</b> article for setup and everyday use.</p>` },
    'settings.files.clear_generated': { name: 'Clear generated images', content: `<p>Removes generated previews and thumbnails from disk to shrink backups. You can regenerate them later from <b>Settings → Maintenance</b>.</p>` },
    'settings.database.library_reset': { name: 'Library reset', content: `<p>Under <b>Settings → Maintenance</b>, Library reset empties media by type (or all types) and tags by category (or all tags and categories). It is not Trash: by default items go to Trash, with optional permanent delete. Media file deletion is optional and only applies to media. Media types, non-category fields, pinned assignments of remaining fields, and database settings stay.</p>` },
    'sets.tools.video_preview': { name: 'Video preview', content: `<p>Video previews include static thumbnails, preview grids, hover timeline frames from the grid sprite, and hover playback. Generation runs as background tasks and cards update when previews are ready.</p><p>With big preview enabled, right-click the enlarged preview to set the current frame as the video thumbnail.</p><p>Clearing generated images can reduce backup size, but previews will need to be generated again.</p>` },
    'settings.plugins': { name: 'Plugins', content: `<p>The Plugins tab lists installed and bundled plugins, lets you enable or disable them, and can install packs from a zip or folder. Store builds may ship without Adult; download the Adult zip from mediachips.app and install it here.</p><p>When the Adult plugin is enabled, its scraper settings appear on this tab. When Stash import is enabled, its import panel appears here as well.</p>` },
    'settings.plugins.list': { name: 'Installed plugins', content: `<p>Enable or disable installed plugins and install packs from a zip or folder under <b>Settings → Plugins</b>.</p>` },
    data_scraper: { name: 'Data scraper', content: `<p>Adult scrapers (performer info and scene matching) are provided by the optional Adult plugin under <b>Settings → Library & tags</b>. Enter a ThePornDB API key, map metadata fields, then scrape from a performer tag or a video.</p><p><b>Performers:</b> create a Tag category field, pin fields that should receive scraper values, configure mapping, open a performer tag and click <b>Scrape info</b>.</p><p><b>Scenes:</b> videos need fingerprints (oshash). Use Find scene / auto-scrape from a video or batch actions to match by fingerprint or title, then transfer tags, poster and optional player markers.</p>` },
    database: { name: 'Database', content: `<p>Database settings manage local databases, backups, the application data folder and maintenance tools: fingerprint backfill, video codec backfill, find missing files, and generate or clear preview images.</p>` },
    'database.open_folder': { name: 'Open data folder', content: `<p>Opens the application data directory that holds databases and generated files. Available under <b>Settings → Maintenance</b>.</p>` },
    'database.add': { name: 'Adding a database', content: `<p>You can create several databases and switch between them. This is useful for separate libraries or testing a new structure without changing the main catalog.</p>` },
    'database.backups': { name: 'Manage backups', content: `<p>Backups protect the current database state. Create backups before large imports, bulk edits, restores or experiments with metadata structure.</p>` },
    'database.backups.create': { name: 'Creating backups', content: `<p>Backup creation saves database data and, depending on settings, generated images. Remove generated previews first if you need a smaller archive.</p>` },
    'database.backups.restore': { name: 'Restoring backups', content: `<p>Restoring replaces the current database. Create a backup of the current state first if you may need to return to it.</p>` },
    'settings.about': { name: 'About and registration', content: `<p>The About tab contains app information and registration state. When the app is not registered, the free library is limited to 100 media items. Register with a lifetime activation key to unlock unlimited media.</p>` },
  },
  pt: {
    app: { name: 'Aplicativo', content: `<p>O MediaChips é um catálogo de mídia local. Ele armazena seu banco de dados localmente, funciona por uma interface de navegador e pode transmitir mídia pelo endereço do servidor local exibido na página inicial.</p><p>O aplicativo é baseado em arquivos de mídia, campos de metadados personalizados, valores de tags, filtros, playlists e no player de vídeo integrado.</p>` },
    'app.first_launch': { name: 'Primeira inicialização', content: `<p>Uma boa configuração inicial é:</p><ol><li>Abra <b>Configurações → Biblioteca</b> e crie os campos de metadados necessários.</li><li>Crie pelo menos um campo do tipo <b>Categoria de tag</b> se quiser categorias de tags.</li><li>Na mesma aba, abra <b>Tipos de mídia</b> e fixe campos ao tipo de mídia Vídeo.</li><li>Abra uma página de mídia e adicione arquivos ou pastas.</li><li>Use filtros, configurações de visualização e abas salvas para organizar a biblioteca.</li></ol>` },
    'app.core_concepts': { name: 'Conceitos básicos', content: `<p><b>Mídias</b> são arquivos na biblioteca. <b>Tipos de mídia</b> definem quais extensões pertencem ao mesmo grupo.</p><p><b>Metadados personalizados</b> definem o modelo de dados. Um <b>campo de metadados</b> é a definição, e um <b>valor de metadados</b> é o que você preenche para um arquivo de mídia ou tag específico.</p><p>Um campo do tipo <b>Categoria de tag</b> cria uma categoria de tags. Suas tags podem ser atribuídas a mídias e a outras tags.</p>` },
    ui: { name: 'Interface do usuário', content: `<p>A interface é organizada em torno do menu de navegação, da barra do aplicativo, do <b>painel de controle</b> fixo nas páginas de itens, do painel de filtros e de abas opcionais. No desktop, as páginas de mídia e tags usam um <b>layout de navegador</b> de três painéis (barra lateral, grade, Inspector). A maioria das ações está disponível na barra do aplicativo, no painel de controle ou nos menus de contexto dos itens.</p>` },
    'ui.menu': { name: 'Menu', content: `<p>O menu de navegação é agrupado em <b>Biblioteca</b> (Início, tipos de mídia, Playlists e Marcadores opcionais), <b>Tags</b> (categorias de tags; as ocultas ficam sob um spoiler) e <b>Sistema</b> (Configurações).</p><p>Os links de tipos de mídia abrem páginas de mídia. Os links de categorias de tags abrem páginas com valores de tags de campos do tipo Categoria de tag. A visibilidade de Playlists e Marcadores no menu é controlada em <b>Configurações → Aparência</b>.</p>` },
    'ui.useToolbarStore': { name: 'Barra de ferramentas', content: `<p>A barra do aplicativo muda conforme a página atual. Nas páginas de mídia e tags, ela mantém as ações de <b>adicionar</b>, <b>selecionar</b>, <b>abas</b> e <b>aleatório</b>.</p><p>Ordenação, aparência e filtros para páginas de itens ficam no <b>painel de controle</b> fixo abaixo da barra do aplicativo. O painel de aparência altera tamanho dos cartões, espaçamento, modo de visualização e <b>itens por página</b> (25, 50, 75, 99 ou ∞ para rolagem infinita) da página atual.</p>` },
    'ui.control_deck': { name: 'Painel de controle', content: `<p>Toda página de itens de mídia e tags tem um <b>painel de controle</b> fixo abaixo da barra do aplicativo. Ele mostra o título da página, contagem de itens, ordenação, agrupamento, edição de campos fixados, aparência e filtros. O painel permanece visível ao rolar.</p><p>Ordenação e agrupamento abrem como campos completos no desktop. No celular, ficam como botões de ícone para manter uma linha. Aparência altera tamanho dos cartões, espaçamento, modo de visualização e itens por página. Filtros expandem dentro do painel.</p>` },
    'ui.browser_layout': { name: 'Layout do navegador', content: `<p>No desktop, páginas de mídia e tags usam sempre um layout de navegador de três painéis: barra lateral esquerda (biblioteca e tags), grade central e <b>Inspector</b> à direita. Clique em um cartão para inspecionar; clique duplo para editar. O alternador de layout clássico foi removido.</p><p>Recolha ou expanda a barra lateral e o inspector com os botões do painel. A barra lateral de tags suporta busca, expandir/recolher categorias e criar tag a partir da consulta de busca.</p>` },
    'ui.edit_dialogs': { name: 'Diálogos de edição', content: `<p>Diálogos de edição de mídia e tags usam cabeçalho compacto e controles mais densos. O painel esquerdo de mídia mostra miniatura ou prévia de vídeo com ações de edição abaixo.</p><p>O bloco de visão geral (info do arquivo ou tag, datas, caminho, preenchimento) pode recolher para uma linha de resumo. Use <b>Configurações → Aparência → Visão geral detalhada na edição</b> ou alterne pelo cabeçalho do resumo. Opções relacionadas: ícones de meta campos e entrada mista de tags na mesma seção Aparência.</p>` },
    'ui.tabs': { name: 'Abas', content: `<p>As abas permitem manter abertas páginas importantes de mídia, tags e filtros. Use o botão de aba na barra de ferramentas para salvar o estado atual da página e voltar a ele depois.</p>` },
    'ui.filters': { name: 'Filtros', content: `<p>O painel de filtros permite combinar condições para dados de arquivo, campos integrados, campos de metadados fixados e valores de tags. Os filtros podem ser ativados, desativados, removidos, salvos e carregados. As condições de tags podem usar o modo <b>somente</b> para exigir uma correspondência exclusiva.</p><p>Nas páginas de mídia, o localizador de duplicatas pode substituir temporariamente os filtros normais e mostrar arquivos provavelmente duplicados (por fingerprint para a maioria das mídias e por caminho para imagens).</p>` },
    'ui.filters.local_ai': { name: 'Ajuda de IA para filtros', content: `<p><b>Ajuda de IA</b> transforma um pedido curto em linhas concretas de filtro. Tudo fica neste computador — sem APIs na nuvem.</p><h3>Antes de começar</h3><ol><li>Abra <b>Configurações → Processamento de mídia → IA local</b>.</li><li>Ative a IA local e baixe o modelo uma vez (~1 GB).</li><li>Aguarde até o status ser baixado ou carregado.</li></ol><p>Até o modelo estar pronto, o botão <b>Ajuda de IA</b> permanece inativo.</p><h3>No painel de filtros</h3><ol><li>Abra os filtros no modo <b>Completo</b>.</li><li>Digite um objetivo, por exemplo <code>rating &gt; 4</code>, <code>favorite</code>, <code>not watched month</code>, <code>1080p</code> ou <code>Tags: name</code>.</li><li>Clique em <b>Ajuda de IA</b>, revise os filtros sugeridos e clique em <b>Aplicar</b>.</li><li>Clique no <b>Aplicar</b> principal no painel de filtros para executá-los na biblioteca.</li></ol><p>Meta campos fixados funcionam por nome (<code>Girls: Lara</code>). Nomes de tags viram IDs ao aplicar. Campos ou tags desconhecidos são ignorados. Para detalhes de configuração, veja <b>Configurações → IA local</b>.</p>` },
    'ui.selection': { name: 'Modo de seleção', content: `<p>O modo de seleção é usado para ações em massa. Selecione vários arquivos de mídia ou tags e use as ações da barra do aplicativo para editar valores de metadados, organizar por tag ou realizar outras operações em lote.</p>` },
    media: { name: 'Biblioteca de mídia', content: `<p>As páginas de mídia mostram arquivos do tipo de mídia selecionado. A página oferece paginação ou rolagem infinita (∞ em itens por página), filtros, ordenação, personalização de cartões, adição por arrastar e soltar e ações rápidas.</p>` },
    'media.adding': { name: 'Adicionando mídia', content: `<p>Adicione mídia pela barra do aplicativo em uma página de mídia. No Electron, você pode escolher pastas diretamente; no navegador, pode colar caminhos.</p><p>A caixa de diálogo de adição oferece verificação de duplicatas, caminhos excluídos e análise opcional de tags a partir dos caminhos dos arquivos. A adição inicia uma tarefa em segundo plano, visível na lista de tarefas.</p><p>Quando a importação termina, o diálogo de resultado pode mostrar <b>Melhorar adicionados</b> — passos opcionais como tags de caminho, grades de prévia, rostos, CLIP, capítulos, organizar por tag e scrape de cenas. Use o ícone de ajuda ao lado de cada caixa de seleção.</p>` },
    'media.adding.neighbor_tags': { name: 'Tags de mídias semelhantes', content: `<p>Sugere tags de itens visualmente semelhantes já na biblioteca (vizinhos por visual hash / fingerprint).</p><p>Sobreposições de alta confiança podem ser aplicadas automaticamente; sugestões mais fracas ficam para revisão no diálogo de resultado. Funciona melhor quando vídeos semelhantes já têm boas tags.</p>` },
    'media.adding.blind_faces': { name: 'Tags para rostos desconhecidos', content: `<p>Após a detecção de rostos, grupos de rostos semelhantes sem rótulo podem virar novas tags Person (<code>Person 1</code>, <code>Person 2</code>, …) e ser aplicadas ao vídeo.</p><p>É necessário uma categoria de pessoas em <b>Configurações → Manutenção → Reconhecimento facial</b>. Renomeie essas tags depois na página da tag; adicione fotos se quiser que futuros matches as reutilizem.</p>` },
    'media.adding.chapters': { name: 'Capítulos automáticos', content: `<p>Detecta cortes de cena (e sinais relacionados como silêncio/títulos, quando disponíveis) com ffmpeg e os salva como marcas de capítulo na linha do tempo.</p><p>Capítulos automáticos existentes são ignorados, a menos que você regenere. Favoritos manuais e marcas com tags nunca são removidos. Você também pode executar isso depois em <b>Configurações → Processamento de mídia</b>.</p>` },
    'media.adding.organize': { name: 'Organizar em pastas de tags', content: `<p>Move os arquivos recém-adicionados para pastas sob uma raiz escolhida, usando sua última estrutura de <b>Organizar por tag</b> (ordem de categorias e nomes).</p><p>Confirme a raiz com cuidado — os arquivos são movidos no disco e os caminhos na base são atualizados. Depois você também pode organizar qualquer seleção pela barra do aplicativo no modo de seleção.</p>` },
    'media.parser': { name: 'Analisador de tags de caminho', content: `<p>Quando a análise de tags está ativada, o aplicativo separa nomes de pastas e arquivos por espaços, vírgulas, sublinhados, hífens, pontos e parênteses; depois compara as expressões com nomes de tags e sinônimos.</p><p>Se encontrar uma correspondência, a tag será atribuída ao arquivo de mídia. Nomes de tags mais longos têm preferência sobre prefixos mais curtos na mesma categoria.</p><p>O analisador neural local opcional é usado apenas para sugerir novas tags a partir dos caminhos, e não para atribuir automaticamente tags existentes.</p><p>As opções do analisador são configuradas nas configurações do campo de metadados usado como categoria de tags.</p><p>No diálogo de resultado da importação, <b>Autotag a partir de caminhos</b> executa o mesmo analisador nos arquivos recém-adicionados.</p>` },
    'media.adding.visual_search': { name: 'Índice de pesquisa visual', content: `<p>Cria um índice local de embeddings CLIP para vídeos, permitindo <b>Find scene</b>, busca semanticamente semelhante e ferramentas visuais relacionadas.</p><p>No diálogo de resultado da importação, ative <b>Preparar a busca de cenas por descrição</b> em Melhorar. O modelo CLIP é baixado uma vez (~150 MB) após confirmação e fica neste computador.</p><p>Você também pode preencher o índice depois em <b>Configurações → Manutenção → Índice semântico CLIP</b>. A indexação não cria tags a partir dos quadros.</p>` },
    'media.face_recognition': { name: 'Reconhecimento facial', content: `<p>O reconhecimento facial encontra rostos em vídeos e pode anexar tags de pessoas automaticamente. Tudo roda localmente. O modelo de detecção SCRFD (~16 MB) e o modelo de reconhecimento InsightFace R50 (~170 MB) são baixados uma vez nas configurações ou na primeira detecção/inscrição/correspondência, somente após você confirmar o download.</p><h3>Configuração inicial</h3><ol><li>Abra <b>Configurações → Processamento e manutenção → Reconhecimento facial</b>.</li><li>Escolha uma categoria de tags de <b>pessoas</b> — qualquer categoria que armazene pessoas com fotos de rosto. Cada pessoa que você quer reconhecer precisa de uma foto na página da tag (_main ou _avatar).</li><li>Clique em <b>Lembrar rostos das fotos</b> para o app aprender essas pessoas.</li><li>Clique em <b>Encontrar rostos em vídeos</b>. Com as configurações padrão, a correspondência roda logo após a detecção e aplica tags de pessoas.</li></ol><h3>Uso diário</h3><p>Após a configuração, você não precisa do assistente completo toda vez:</p><ul><li>Clique com o botão direito em um vídeo → <b>Detectar rostos</b> para escanear esse vídeo e abrir o diálogo de revisão</li><li>Ou use a opção no diálogo de resultado da importação</li><li>Ou execute uma varredura da biblioteca novamente em Configurações</li></ul><p>Varreduras da biblioteca armazenam embeddings faciais para correspondência, não uma galeria de recortes. Prévias de recortes são geradas apenas para o vídeo que você está revisando.</p><p>Quando adicionar novas pessoas com fotos, execute <b>Lembrar rostos das fotos</b> novamente (ou reconstrua a biblioteca de rostos) e depois detecte/corresponda.</p><h3>Dicas</h3><ul><li>Mantenha <b>Corresponder logo após encontrar rostos</b> e <b>Aplicar tags automaticamente</b> ativados para o fluxo mais simples.</li><li>Se aparecerem correspondências falsas, aumente a confiança em Opções avançadas ou use <b>Apenas sugerir</b>.</li><li>A etapa 5 (correspondência manual) só é necessária se a correspondência automática estiver desativada ou se quiser remapear rostos existentes.</li></ul>` },
    'media.view': { name: 'Visualização e ordenação', content: `<p>Use a ordenação para ordenar mídia por nome, caminho do arquivo, data, classificação, campos integrados ou campos de metadados fixados. Ordenação, agrupamento, aparência e filtros ficam no <b>painel de controle</b> fixo abaixo da barra do aplicativo; no celular, ordenação e agrupamento viram botões de ícone.</p><p>O painel de aparência controla tamanho dos cartões, espaçamento, modo de exibição e itens por página. Páginas de vídeo podem usar visualizações em cartão, linha, imagem larga ou masonry conforme as configurações.</p>` },
    'media.file_paths': { name: 'Caminhos de arquivos', content: `<p>Cada arquivo de mídia armazena um caminho, extensão, nome de arquivo e dados de prévia gerados. Se os arquivos forem movidos no disco, use as ferramentas de edição de caminho em vez de importar novamente a biblioteca.</p><p>A ferramenta de edição de caminhos em massa pode procurar um segmento de caminho e substituí-lo em muitos registros de mídia de uma só vez.</p>` },
    tags: { name: 'Tags', content: `<p>Tags são valores dentro de campos de metadados do tipo Categoria de tag. Elas podem ser atribuídas a arquivos de mídia e a outras tags, o que permite criar relações como intérprete → país ou filme → ator.</p>` },
    'tags.categories': { name: 'Categorias de tags', content: `<p>Uma categoria de tags é criada por um campo de metadados do tipo Categoria de tag. As configurações da categoria controlam sua visibilidade na navegação, se ela tem campos integrados como classificação ou favorito e quais campos filhos ficam fixados em suas páginas de tags.</p><p>Não é necessária a opção separada <b>Marks in player</b> — qualquer tag de qualquer categoria pode ser usada em marcações do player.</p>` },
    'tags.tag_page': { name: 'Página de tag', content: `<p>Uma página de tag mostra um valor de tag e as mídias vinculadas a ele. Se campos de metadados filhos estiverem fixados, a tag também poderá ter suas próprias imagens, cor, classificação, notas ou outros valores.</p>` },
    'tags.session_focus': { name: 'Foco da sessão', content: `<p><b>Foco da sessão</b> fixa uma tag na sessão atual do navegador para marcar mídias mais rápido, sem procurar a mesma tag repetidamente. Enquanto o foco estiver ativo, uma barra sticky aparece sob a barra do app.</p><h3>Iniciar o foco</h3><ul><li>Clique com o botão direito em um cartão de tag → <b>Focus session</b></li><li>Na página de uma tag, use a ação de foco na barra ou no menu de contexto</li><li>Clique com o botão direito em um chip de tag fixado em um cartão de mídia → <b>Focus session</b></li></ul><p>Escolha <b>Clear focus</b> nos mesmos menus, ou o botão fechar na barra de foco, para encerrar.</p><h3>Barra de foco</h3><ul><li>Clique no chip da tag para abrir a página dessa tag</li><li><b>Tagged media</b> abre a lista filtrada para itens que já têm a tag de foco</li><li><b>Find more to tag</b> abre mídias que ainda <i>não</i> têm a tag de foco</li></ul><h3>Aplicar a tag de foco</h3><p>Com o foco ativo, os menus de contexto de mídia e as ações de seleção incluem <b>Add focus tag</b>. Use em um cartão ou em uma seleção múltipla para atribuir a tag rapidamente.</p><p>O foco vale só para a sessão atual (não é uma configuração permanente). Fechar a janela ou limpar o foco remove-o.</p>` },
    meta: { name: 'Metadados personalizados', content: `<p>Os metadados personalizados são o modelo de dados do aplicativo. Crie campos para as informações que deseja armazenar: texto, números, datas, classificações, caixas de seleção ou valores de tags selecionáveis.</p><p>Os campos são definições. Os valores são preenchidos depois nos cartões de mídia, nas caixas de diálogo de edição ou nas páginas de tags.</p>` },
    'meta.assign': { name: 'Fixar campos de metadados', content: `<p>Fixar (anexar) campos de metadados define onde uma definição de campo fica disponível para o preenchimento de valores.</p><p>O lugar principal para gerenciar essa fixação é <b>Configurações → Biblioteca e tags → Campos de mídia e tags</b>. Alterne entre <b>Tipos de mídia</b> e <b>Categorias de tags</b>, selecione um item na lista e arraste os campos para fixá-los ou desafixá-los.</p><h3>Fixar em tipos de mídia</h3><p>Anexe um campo a um ou mais tipos de mídia, por exemplo, Vídeo. Após fixá-lo, o campo aparece nos cartões de mídia, na caixa de diálogo de edição de mídia, nos filtros e na ordenação.</p><p>Configure isso na caixa de diálogo de edição do campo de metadados, em <b>Fixado</b>, ou em <b>Configurações → Biblioteca e tags → Tipos de mídia</b> ao editar um tipo de mídia.</p><h3>Fixar em categorias de tags</h3><p>Somente campos do tipo <b>Categoria de tag</b> podem ter campos filhos fixados em sua categoria de tags. Um campo filho como País ou Data de nascimento fixado na categoria Intérprete aparece em todas as páginas de tags de intérpretes e na caixa de diálogo de edição da tag.</p><p>Abra o campo Categoria de tag para edição e use a aba <b>Campos filhos</b> na seção <b>Fixado</b>, ou use <b>Configurações → Biblioteca e tags → Campos de mídia e tags</b> com a visualização <b>Categorias de tags</b>.</p><p><b>Importante:</b> remover uma fixação de um tipo de mídia ou categoria de tags também exclui todos os valores armazenados desse campo nas mídias ou tags afetadas.</p>` },
    meta_types: { name: 'Tipos de campo', content: `<p>O tipo de campo controla como os valores são editados, exibidos, filtrados e ordenados. Escolha o menor tipo que corresponda aos dados necessários.</p>` },
    'meta_types.tags': { name: 'Categoria de tag', content: `<p>Aqui você cria e configura uma categoria de tags. Uma página para essa categoria aparece no menu de navegação — adicione as próprias tags nessa página. Use-a para gêneros, pessoas, países, estúdios, cores ou qualquer classificação reutilizável.</p><p>Tags desta categoria podem ser ligadas a marcações do player sem ativar uma opção especial de marks.</p>` },
    'meta_types.string': { name: 'Texto', content: `<p>Campos de texto armazenam descrições, notas e valores livres. O editor começa com uma linha e cresce com o texto (mesmo padrão das bookmarks). Eles são úteis quando o valor não é reutilizado como tag.</p>` },
    'meta_types.number': { name: 'Número', content: `<p>Campos numéricos armazenam contagens, tamanhos, pontuações ou quaisquer dados numéricos. Eles podem ser usados em filtros e ordenação.</p>` },
    'meta_types.boolean': { name: 'Caixa de seleção', content: `<p>Campos de caixa de seleção armazenam valores sim/não. Use-os para sinalizadores independentes de favoritos ou indicadores.</p>` },
    'meta_types.rating': { name: 'Classificação', content: `<p>Classificação é um campo numérico exibido como estrelas ou outro ícone. Configure o valor máximo, a cor, o ícone e meios passos nas configurações do campo.</p>` },
    'meta_types.date': { name: 'Data', content: `<p>Campos de data armazenam datas como data de lançamento, aniversário, data da última reprodução ou data de arquivamento. Eles funcionam bem com filtros de data.</p>` },
    playlists: { name: 'Playlists', content: `<p>O MediaChips oferece dois tipos de playlist na página Playlists:</p><ul><li><b>Playlists inteligentes</b> seguem regras de filtro salvas e são atualizadas automaticamente quando sua biblioteca muda.</li><li><b>Minhas playlists</b> armazenam uma lista fixa, ordenada manualmente, de vídeos escolhidos por você.</li></ul>` },
    'playlists.smart': { name: 'Playlists inteligentes', content: `<p>Playlists inteligentes são filas de reprodução dinâmicas baseadas em critérios de filtro salvos. Elas não são listas fixas: todos os vídeos que correspondem aos filtros salvos são incluídos, e a contagem é atualizada quando você adiciona, edita ou remove mídias.</p><h3>Como criar uma playlist inteligente</h3><ol><li>Abra uma página de mídia do tipo <b>Vídeo</b>.</li><li>Abra o painel de filtros e adicione as condições necessárias: tags, classificação, favoritos, dados de arquivo, campos de metadados fixados e muito mais.</li><li>Aplique os filtros e confirme se o resultado está correto.</li><li>Clique em <b>Salvar</b> no painel de filtros, digite um nome e confirme.</li><li>O filtro salvo aparece na página Playlists, em <b>Playlists inteligentes</b>.</li></ol><h3>Reprodução</h3><p>Clique em um cartão de playlist inteligente ou no botão de reprodução na linha da lista. A reprodução começa pelo primeiro vídeo correspondente e depois carrega toda a fila filtrada no player. Use o painel de playlist do player para navegar para o vídeo anterior ou seguinte.</p><h3>Atualizando os critérios</h3><p>Para alterar os vídeos incluídos, abra a página de mídia de vídeo, carregue o filtro salvo pelos chips de filtro, ajuste as condições e salve novamente. Filtros salvos com o mesmo nome no tipo de mídia Vídeo continuarão aparecendo como playlists inteligentes.</p>` },
    'playlists.manual': { name: 'Playlists manuais', content: `<p>Playlists manuais são filas de reprodução salvas que você monta. Use <b>Adicionar nova playlist</b> para criar uma e depois adicione vídeos pelos menus de contexto dos cartões de mídia.</p><p>Um cartão de playlist mostra miniaturas de seus primeiros vídeos. Clique nas miniaturas para iniciar a reprodução pelo primeiro item ou clique no nome da playlist para editar a lista, renomeá-la ou exportá-la. O player usa a playlist para a navegação anterior/seguinte.</p>` },
    markers: { name: 'Marcadores', content: `<p>Marcadores são momentos salvos de vídeos. A página Marcadores os reúne de toda a biblioteca e os mostra como cartões com rolagem infinita.</p><p>No player você pode criar um favorito, um indicador (incluindo capítulos) ou associar <b>qualquer tag de qualquer categoria</b>. Volte a eles por esta página ou pelo painel de marcações do player.</p>` },
    player: { name: 'Player de vídeo', content: `<p>O player integrado oferece controles de reprodução, playlists, marcações, miniaturas, edição de metadados e ações de exclusão. Ele é otimizado para trabalhar com arquivos de vídeo dentro do catálogo, e não apenas para assisti-los.</p>` },
    'player.formats': { name: 'Formatos compatíveis', content: `<p>O player usa o mecanismo do navegador para reproduzir diretamente arquivos compatíveis como MP4 (H.264 + AAC) e WebM (VP8/VP9 + Opus).</p><p>Quando <strong>Transcodificar formatos incompatíveis</strong> está ativado, MKV, AVI, WMV, HEVC e outros formatos incompatíveis com o navegador são convertidos dinamicamente pelo FFmpeg em segmentos curtos enquanto você assiste. A reprodução geralmente começa em poucos segundos.</p><p><strong>Importante:</strong> a transcodificação ao vivo usa bastante CPU. Se a reprodução direta falhar e a transcodificação estiver ativada, a prévia ao passar o mouse sobre o cartão pode tentar uma vez o fluxo convertido. Para formatos sem prévia, abra o player integrado.</p><h3>Formatos recomendados para reprodução direta</h3><ul><li>MP4 com vídeo H.264 e áudio AAC.</li><li>WebM com vídeo VP8/VP9 e áudio Opus.</li></ul>` },
    'player.hotkeys': { name: 'Atalhos do player', content: playerHotkeys.pt },
    'player.marks_playlists': { name: 'Marcações e playlists', content: `<p>O player pode mostrar a playlist atual e o painel de marcações. Use marcações para salvar momentos importantes — favoritos, indicadores/capítulos ou uma marcação ligada a qualquer tag — e playlists para controlar a sequência de reprodução.</p><p>O quadro atual pode ser salvo como miniatura, e os valores de metadados podem ser editados sem sair do player.</p>` },
    sets: { name: 'Configurações', content: `<p>As configurações são organizadas em abas: Geral, Aparência, Biblioteca, Arquivos, Banco de dados, Plugins e Sobre. As opções do player de vídeo e de prévias ficam em Geral. Os scrapers Adult aparecem em Plugins quando o plugin Adult está ativado.</p>` },
    'settings.general': { name: 'Geral', content: `<p>As configurações gerais controlam idioma, acesso do navegador/LAN, comportamento padrão de filtros, contagem de visualizações, comportamento na bandeja, proteção por senha, player de vídeo integrado, prévias nos cartões de vídeo e IA local opcional. O endereço do servidor local na página inicial pode ser copiado para acesso de outro dispositivo.</p><p>Ative o acesso LAN para abrir o catálogo de telefones na mesma rede; no navegador você também pode instalar o MediaChips como PWA (Adicionar à tela inicial).</p>` },
    'settings.general.app': { name: 'App e rede', content: `<p>Em <b>Configurações → Geral</b> você controla o acesso LAN, a URL do servidor local exibida para outros dispositivos e pode instalar o MediaChips como PWA.</p><p>Veja também <b>Acesso LAN no telefone</b> e <b>Instalar como app (PWA)</b>.</p>` },
    'settings.general.lan_phone': { name: 'Acesso LAN no telefone', content: `<p>Ative <b>Permitir acesso LAN</b> em <b>Configurações → Geral</b> para abrir o catálogo de telefones na mesma rede. Copie a URL do servidor local da página inicial ou das configurações gerais para o navegador do telefone.</p><p>Com o acesso LAN ativado, a página inicial mostra dicas para o telefone: instalar/adicionar à tela inicial. Se a shell instalada parecer desatualizada, force a atualização da página (ou limpe os dados do site / reinstale o PWA) no telefone.</p>` },
    'settings.general.pwa_install': { name: 'Instalar como app (PWA)', content: `<p>Em um navegador (não no app Electron para desktop), o MediaChips pode ser registrado como Progressive Web App. Use <b>Instalar app</b> quando o navegador oferecer, ou menu do navegador → Adicionar à tela inicial.</p><p>A instalação geralmente exige HTTPS (ou um proxy reverso). Se o telefone ficar preso a uma shell de UI antiga após uma atualização, force a atualização da página ou limpe os dados do site / reinstale o PWA.</p>` },
    'settings.general.locale': { name: 'Idioma', content: `<p>Escolha o idioma da interface em <b>Configurações → Geral</b>. A alteração se aplica a toda a interface do app e à ajuda integrada onde existirem traduções.</p>` },
    'settings.general.login': { name: 'Proteção por senha', content: `<p>Bloqueio opcional por senha para o app e a interface no navegador. Quando ativado, abrir o MediaChips exige a senha definida aqui.</p>` },
    'settings.general.player': { name: 'Player de vídeo', content: `<p>As opções do player integrado ficam em <b>Configurações → Visualização</b>: player do sistema, janela separada, restaurar posição, transcodificação e controles relacionados.</p><p>Veja também <b>Formatos compatíveis</b> e <b>Atalhos do player</b>.</p>` },
    'settings.general.local_ai': { name: 'IA local', content: `<p>A IA local é um assistente opcional no dispositivo (Qwen2.5 1.5B, cerca de 1 GB). Responde no idioma da interface, usa a documentação integrada para perguntas de como fazer e nunca chama serviços de IA na nuvem.</p><h3>Configuração</h3><ol><li>Abra <b>Configurações → Processamento e manutenção → IA local</b>.</li><li>Ative <b>Ativar IA local</b>.</li><li>Clique em <b>Baixar modelo</b> e aguarde até o status estar pronto.</li></ol><p>Carregar o modelo usa cerca de 2–3 GB de RAM.</p><h3>Onde usar</h3><ul><li><b>Chat</b> — menu Ajuda → IA local, ou <b>Abrir chat</b> nas configurações após o modelo estar pronto.</li><li><b>Filtros</b> — digite um objetivo e use <b>Ajuda de IA</b>, depois aplique as linhas de filtro sugeridas.</li><li><b>Construtor de regex</b> — peça um padrão e aplique ou descarte a sugestão.</li><li><b>Assistência de metadados</b> — ajuda opcional onde o painel de IA local é exibido.</li></ul><p>Se <b>Ajuda de IA</b> estiver acinzentada, o modelo ainda não está ativado ou baixado.</p>` },
    'settings.appearance': { name: 'Aparência', content: `<p>As configurações de aparência controlam modo escuro, cores do tema, cartões, layout da página (incluindo Playlists/Marcadores na navegação e chips de filtros salvos), o alternador de <b>visão geral detalhada na edição</b>, páginas visíveis na paginação e modo SFW. Aparência por página, como tamanho dos cartões e itens por página, também pode ser alterada no painel de controle nas páginas de mídia e tags.</p>` },
    'settings.appearance.theme': { name: 'Modo escuro', content: `<p>Escolha tema claro, escuro ou do sistema em <b>Configurações → Aparência</b>. Sistema segue a preferência do SO.</p>` },
    'settings.appearance.colors': { name: 'Cores do tema', content: `<p>Defina cores de destaque primárias e secundárias da interface em <b>Configurações → Aparência</b>.</p>` },
    'settings.appearance.cards': { name: 'Cartões', content: `<p>Densidade dos cartões e quais campos aparecem nos cartões de mídia e tags. Configure os padrões em <b>Configurações → Aparência</b>; o tamanho dos cartões por página também está disponível no painel de controle.</p>` },
    'settings.appearance.page': { name: 'Layout da página', content: `<p>Opções de layout da página em <b>Configurações → Aparência</b>:</p><ul><li><b>Conjuntos de filtros salvos</b> — mostrar chips de aplicação rápida abaixo do título da página.</li><li><b>Botão de ação rápida</b> — botão flutuante com ações da barra do aplicativo.</li><li><b>Ícones de campos de metadados</b> no diálogo de edição.</li><li><b>Visão geral detalhada na edição</b> — se a visão geral começa expandida.</li><li><b>Campo combinado de tags</b> — uma entrada de tags em vez de um campo por categoria.</li><li><b>Ícones nos chips de filtro</b>.</li><li><b>Tamanho do espaçamento</b> entre itens (XS–XL).</li><li><b>Páginas visíveis</b> na paginação (5–15).</li></ul>` },
    'settings.appearance.editing_overview': { name: 'Visão geral na edição', content: `<p>Controla se o painel de visão geral nos diálogos de edição de mídia/tags começa expandido. Quando recolhido, você vê um resumo curto e o progresso de preenchimento; expanda para ver estatísticas completas, datas e caminho do arquivo.</p><p>Encontre o alternador em <b>Configurações → Aparência → Layout da página</b>. Alterá-lo em qualquer diálogo de edição atualiza a preferência global para todos os diálogos de edição.</p>` },
    'settings.appearance.sfw': { name: 'Modo SFW', content: `<p>O modo SFW oculta ou desfoca miniaturas sensíveis para visualização mais segura em ambientes compartilhados ou públicos. Encontre-o em <b>Configurações → Geral</b>.</p>` },
    'settings.video': { name: 'Vídeo', content: `<p>As opções do player e das prévias de cartões ficam em <b>Configurações → Geral</b>: player do sistema, janela separada, restauração da posição de reprodução, miniaturas estáticas, reprodução ao passar o mouse, transcodificação ao vivo e opções relacionadas.</p>` },
    'settings.library': { name: 'Biblioteca', content: `<p>As configurações da biblioteca definem como o catálogo é estruturado: campos de metadados personalizados, tipos de mídia, fixação de campos e tags rápidas a partir de caminhos.</p>` },
    'media.types': { name: 'Tipos de mídia', content: `<p>Os tipos de mídia agrupam arquivos por extensão e definem quais campos de metadados estão disponíveis em suas páginas de mídia. Vídeo é o principal tipo compatível.</p><p>Abra um tipo de mídia para alterar os campos de metadados fixados e sua visibilidade na navegação.</p>` },
    'settings.files': { name: 'Arquivos', content: `<p>As configurações de arquivos gerenciam a edição de caminhos em massa e as pastas monitoradas. O preenchimento de fingerprints, a recuperação de arquivos ausentes e as ferramentas de prévias geradas ficam em <b>Configurações → Fontes e importação</b>.</p>` },
    'sets.tools.quick_tags': { name: 'Tags rápidas', content: `<p>Tags rápidas analisa palavras comuns nos caminhos dos arquivos e ajuda a criar valores de tags mais rapidamente. É útil após importar uma biblioteca com nomes significativos de pastas ou arquivos.</p>` },
    'settings.library.parse_tags': { name: 'Analisar tags da biblioteca', content: `<p>Ferramentas em <b>Configurações → Biblioteca e tags</b> para analisar tags a partir de caminhos de arquivos e pastas em toda a biblioteca. Útil após importar mídia com nomes de caminho significativos.</p>` },
    'sets.tools.bulk_paths': { name: 'Edição de caminhos em massa', content: `<p>A edição de caminhos em massa pesquisa registros de mídia por um fragmento de caminho e mostra uma prévia da substituição antes de aplicá-la. Use-a depois de mover uma pasta ou alterar o caminho de uma unidade.</p>` },
    'settings.files.folder_tags': { name: 'Tags de pastas', content: `<p>Atribui tags com base na estrutura de pastas ao adicionar mídia. Configure em <b>Configurações → Biblioteca e tags</b>.</p>` },
    'sets.tools.watched_folders': { name: 'Pastas monitoradas', content: `<p>Pastas monitoradas verificam automaticamente as pastas configuradas e adicionam novos arquivos. A verificação pode ser lenta em pastas grandes; portanto, configure apenas as pastas que realmente deseja monitorar.</p><p>Fique atento às alterações na pasta. Arquivos novos e perdidos serão mostrados. Pode funcionar lentamente em processadores fracos e em mídias de armazenamento lentas com um grande número de arquivos.</p><h3>Qual é a diferença entre pastas monitoradas e a navegação em pastas?</h3><p>As pastas monitoradas são verificadas em busca de arquivos novos e perdidos. A página Pastas e os seletores funcionam à parte: abrem apenas os locais disponíveis para o MediaChips. Adicionar uma pasta monitorada não altera esses locais.</p><p>Os locais disponíveis para navegação dependem do dispositivo e da configuração. Você pode ver a lista atual na página Pastas e nas janelas de seleção de pastas.</p><p>No Docker, são as pastas montadas em <code>/media</code> ou listadas em <code>MEDIA_CHIPS_MEDIA_ROOTS</code>.</p>` },
    'settings.files.content_hash': { name: 'Fingerprints de duplicatas', content: `<p>Consulte <b>Banco de dados → Fingerprints de duplicatas</b>. Os fingerprints híbridos substituíram as antigas ferramentas separadas de hash de conteúdo e oshash.</p>` },
    'database.fingerprint': { name: 'Fingerprints de duplicatas', content: `<p>O preenchimento de fingerprints cria fingerprints híbridos usados para detectar duplicatas: oshash para vídeos e arquivos grandes, SHA-256 para mídias menores que não são vídeo. Arquivos novos geralmente recebem fingerprints durante a importação; execute o preenchimento para mídias mais antigas. Os fingerprints também são usados para correspondência de cenas e recuperação de arquivos movidos.</p>` },
    'database.video_codec': { name: 'Preenchimento de codec de vídeo', content: `<p>Escaneia vídeos para armazenar metadados de codec usados por filtros e decisões do player. Execute em <b>Configurações → Biblioteca e tags</b> para mídia antiga sem informações de codec.</p>` },
    'settings.files.find_missing': { name: "Restaurar caminhos de arquivos movidos", content: `<p>Verifica pastas em unidades conectadas para localizar arquivos que correspondam a mídias com caminhos inválidos no banco de dados. Correspondências fortes usam hashes/fingerprints armazenados; correspondências por tamanho também exigem que o nome do arquivo seja igual.</p>` },
    'settings.files.generated_previews': { name: 'Prévias geradas', content: `<p>Gere ou limpe miniaturas de prévia, grades e imagens de marcadores armazenadas no disco para os vídeos do banco de dados. A geração é executada como tarefas em segundo plano. As ferramentas para gerar e limpar miniaturas de imagens também ficam em <b>Configurações → Manutenção</b>.</p>` },
    'settings.files.image_thumbs': { name: 'Miniaturas de imagens', content: `<p>Gera miniaturas para tipos de mídia de imagem. A geração roda como tarefa em segundo plano a partir de <b>Configurações → Biblioteca e tags</b>.</p>` },
    'settings.files.detect_faces': { name: 'Reconhecimento facial', content: `<p>Ponto de entrada em <b>Configurações → Biblioteca e tags</b> para detecção e correspondência facial. Veja o artigo completo <b>Reconhecimento facial</b> para configuração e uso diário.</p>` },
    'settings.files.clear_generated': { name: 'Limpar imagens geradas', content: `<p>Remove prévias e miniaturas geradas do disco para reduzir backups. Você pode regenerá-las depois em <b>Configurações → Manutenção</b>.</p>` },
    'settings.database.library_reset': { name: 'Redefinir biblioteca', content: `<p>Em <b>Configurações → Manutenção</b>, Redefinir biblioteca esvazia mídias por tipo (ou todos) e tags por categoria (ou todas as tags e categorias). Não é a Lixeira: por padrão os itens vão para a Lixeira, com exclusão permanente opcional. Apagar arquivos vale só para mídia. Tipos de mídia, outros campos, atribuições restantes e ajustes do banco permanecem.</p>` },
    'sets.tools.video_preview': { name: 'Prévia de vídeo', content: `<p>As prévias de vídeo incluem miniaturas estáticas, grades de prévia, quadros da linha do tempo ao passar o mouse a partir do sprite da grade e reprodução ao passar o mouse. A geração é executada como tarefas em segundo plano, e os cartões são atualizados quando as prévias ficam prontas.</p><p>Com a prévia grande ativada, clique com o botão direito na prévia ampliada para definir o quadro atual como miniatura do vídeo.</p><p>Limpar imagens geradas pode reduzir o tamanho do backup, mas as prévias precisarão ser geradas novamente.</p>` },
    'settings.plugins': { name: 'Plugins', content: `<p>A aba Plugins lista plugins instalados e incluídos, permite ativá-los ou desativá-los e pode instalar pacotes de um arquivo zip ou de uma pasta. As versões da loja podem ser distribuídas sem Adult; baixe o zip do Adult em mediachips.app e instale-o aqui.</p><p>Quando o plugin Adult está ativado, suas configurações de scraper aparecem nesta aba.</p>` },
    'settings.plugins.list': { name: 'Plugins instalados', content: `<p>Ative ou desative plugins instalados e instale pacotes de um zip ou pasta em <b>Configurações → Plugins</b>.</p>` },
    data_scraper: { name: 'Scraper de dados', content: `<p>Os scrapers Adult (informações de intérpretes e correspondência de cenas) são fornecidos pelo plugin Adult opcional em <b>Configurações → Biblioteca e tags</b>. Insira uma chave de API do ThePornDB, mapeie os campos de metadados e execute o scraper a partir de uma tag de intérprete ou de um vídeo.</p><p><b>Intérpretes:</b> crie um campo Categoria de tag, fixe os campos que devem receber valores do scraper, configure o mapeamento, abra uma tag de intérprete e clique em <b>Coletar informações</b>.</p><p><b>Cenas:</b> os vídeos precisam de fingerprints (oshash). Use Localizar cena/coleta automática em um vídeo ou ações em lote para fazer a correspondência por fingerprint ou título; depois transfira tags, pôster e marcadores opcionais do player.</p>` },
    database: { name: 'Banco de dados', content: `<p>As configurações do banco de dados gerenciam bancos de dados locais, backups, a pasta de dados do aplicativo e ferramentas de manutenção: preenchimento de fingerprints, preenchimento de codecs de vídeo, localização de arquivos ausentes e geração ou limpeza de imagens de prévia.</p>` },
    'database.open_folder': { name: 'Abrir pasta de dados', content: `<p>Abre o diretório de dados do aplicativo que contém bancos de dados e arquivos gerados. Disponível em <b>Configurações → Manutenção</b>.</p>` },
    'database.add': { name: 'Adicionar banco de dados', content: `<p>Você pode criar vários bancos de dados e alternar entre eles. Isso é útil para bibliotecas separadas ou para testar uma nova estrutura sem alterar o catálogo principal.</p>` },
    'database.backups': { name: 'Gerenciar backups', content: `<p>Os backups protegem o estado atual do banco de dados. Crie backups antes de grandes importações, edições em massa, restaurações ou experiências com a estrutura de metadados.</p>` },
    'database.backups.create': { name: 'Criar backups', content: `<p>A criação de backup salva os dados do banco de dados e, dependendo das configurações, imagens geradas. Remova as prévias geradas antes se precisar de um arquivo menor.</p>` },
    'database.backups.restore': { name: 'Restaurar backups', content: `<p>A restauração substitui o banco de dados atual. Primeiro, crie um backup do estado atual se talvez precise voltar a ele.</p>` },
    'settings.about': { name: 'Sobre e registro', content: `<p>A aba Sobre contém informações do aplicativo e o estado do registro. Quando o aplicativo não está registrado, alguns limites podem ser aplicados, como o número de itens exibidos por página.</p>` },
  },
  de: {
    app: { name: 'Anwendung', content: `<p>MediaChips ist ein lokaler Medienkatalog. Die Datenbank wird lokal gespeichert, die App wird über eine Browseroberfläche bedient und kann Medien über die auf der Startseite angezeigte lokale Serveradresse streamen.</p><p>Die App basiert auf Mediendateien, benutzerdefinierten Metadatenfeldern, Tag-Werten, Filtern, Wiedergabelisten und dem integrierten Videoplayer.</p>` },
    'app.first_launch': { name: 'Erster Start', content: `<p>Für die erste Einrichtung empfiehlt sich:</p><ol><li>Öffnen Sie <b>Einstellungen → Bibliothek</b> und erstellen Sie die benötigten Metadatenfelder.</li><li>Erstellen Sie mindestens ein Feld vom Typ <b>Tag-Kategorie</b>, wenn Sie Tag-Kategorien verwenden möchten.</li><li>Öffnen Sie auf derselben Registerkarte <b>Medientypen</b> und heften Sie Felder an den Medientyp Video an.</li><li>Öffnen Sie eine Medienseite und fügen Sie Dateien oder Ordner hinzu.</li><li>Organisieren Sie die Bibliothek mit Filtern, Ansichtseinstellungen und gespeicherten Registerkarten.</li></ol>` },
    'app.core_concepts': { name: 'Grundbegriffe', content: `<p><b>Medien</b> sind Dateien in der Bibliothek. <b>Medientypen</b> legen fest, welche Dateierweiterungen zusammengehören.</p><p><b>Benutzerdefinierte Metadaten</b> definieren das Datenmodell. Ein <b>Metadatenfeld</b> ist die Definition, ein <b>Metadatenwert</b> ist der für eine bestimmte Mediendatei oder ein Tag eingetragene Wert.</p><p>Ein Feld vom Typ <b>Tag-Kategorie</b> erstellt eine Tag-Kategorie. Ihre Tags können Medien und anderen Tags zugewiesen werden.</p>` },
    ui: { name: 'Benutzeroberfläche', content: `<p>Die Oberfläche ist um das Navigationsmenü, die App-Leiste, das fixierte <b>Steuerfeld</b> auf Elementseiten, den Filterbereich und optionale Registerkarten organisiert. Auf dem Desktop verwenden Medien- und Tag-Seiten ein dreiteiliges <b>Browser-Layout</b> (Seitenleiste, Raster, Inspector). Die meisten Aktionen sind über die App-Leiste, das Steuerfeld oder Kontextmenüs der Elemente verfügbar.</p>` },
    'ui.menu': { name: 'Menü', content: `<p>Das Navigationsmenü ist in <b>Bibliothek</b> (Startseite, Medientypen sowie optional Wiedergabelisten und Markierungen), <b>Tags</b> (Tag-Kategorien; ausgeblendete befinden sich hinter einem Aufklappbereich) und <b>System</b> (Einstellungen) gegliedert.</p><p>Links zu Medientypen öffnen Medienseiten. Links zu Tag-Kategorien öffnen Seiten mit Tag-Werten aus Feldern vom Typ Tag-Kategorie. Die Sichtbarkeit von Wiedergabelisten und Markierungen im Menü wird unter <b>Einstellungen → Aussehen</b> gesteuert.</p>` },
    'ui.useToolbarStore': { name: 'Werkzeugleiste', content: `<p>Die App-Leiste ändert sich je nach aktueller Seite. Auf Medien- und Tag-Seiten bleiben die Aktionen <b>Hinzufügen</b>, <b>Auswählen</b>, <b>Registerkarten</b> und <b>Zufällig</b>.</p><p>Sortierung, Aussehen und Filter für Elementseiten befinden sich im fixierten <b>Steuerfeld</b> unter der App-Leiste. Das Aussehen-Panel ändert Kartengröße, Abstand, Anzeigemodus und <b>Elemente pro Seite</b> (25, 50, 75, 99 oder ∞ für unendliches Scrollen) der aktuellen Seite.</p>` },
    'ui.control_deck': { name: 'Steuerleiste', content: `<p>Jede Medien- und Tag-Elementseite hat ein fixiertes <b>Steuerfeld</b> unter der App-Leiste. Es zeigt Seitentitel, Elementanzahl, Sortierung, Gruppierung, Bearbeitung angehefteter Felder, Aussehen und Filter. Das Feld bleibt beim Scrollen sichtbar.</p><p>Sortierung und Gruppierung öffnen sich auf dem Desktop als volle Felder. Auf Telefonen werden sie zu Symbol-Schaltflächen, damit alles in eine Zeile passt. Aussehen ändert Kartengröße, Abstand, Anzeigemodus und Elemente pro Seite. Filter klappen im Feld auf.</p>` },
    'ui.browser_layout': { name: 'Browser-Layout', content: `<p>Auf dem Desktop verwenden Medien- und Tag-Seiten immer ein dreiteiliges Browser-Layout: linke Seitenleiste (Bibliothek und Tags), zentrales Raster und rechts der <b>Inspector</b>. Klick auf eine Karte zum Inspizieren; Doppelklick zum Bearbeiten. Der Umschalter für das klassische Layout wurde entfernt.</p><p>Seitenleiste und Inspector lassen sich mit den Panel-Schaltflächen ein- und ausklappen. Die Tag-Seitenleiste unterstützt Suche, Kategorien ein-/ausklappen und Tag-Erstellung aus der Suchanfrage.</p>` },
    'ui.edit_dialogs': { name: 'Bearbeitungsdialoge', content: `<p>Medien- und Tag-Bearbeitungsdialoge nutzen einen kompakten Kopfbereich und dichtere Steuerelemente. Das linke Medien-Panel zeigt Miniaturansicht oder Videovorschau mit Bearbeitungsaktionen darunter.</p><p>Der Übersichtsblock (Datei- oder Tag-Info, Daten, Pfad, Ausfüllgrad) kann zu einer Zusammenfassungszeile eingeklappt werden. Verwenden Sie <b>Einstellungen → Aussehen → Detaillierte Übersicht im Bearbeitungsdialog</b> oder schalten Sie im Übersichtskopf um. Verwandte Optionen: Meta-Feld-Symbole und gemischte Tag-Eingabe im selben Aussehen-Bereich.</p>` },
    'ui.tabs': { name: 'Registerkarten', content: `<p>Mit Registerkarten bleiben wichtige Medien-, Tag- und gefilterte Seiten geöffnet. Verwenden Sie die Registerkarten-Schaltfläche in der Werkzeugleiste, um den aktuellen Seitenzustand zu speichern und später dorthin zurückzukehren.</p>` },
    'ui.filters': { name: 'Filter', content: `<p>Der Filterbereich kombiniert Bedingungen für Dateidaten, integrierte Felder, angeheftete Metadatenfelder und Tag-Werte. Filter können aktiviert, deaktiviert, entfernt, gespeichert und geladen werden. Tag-Bedingungen können den Modus <b>nur</b> für eine exklusive Übereinstimmung verwenden.</p><p>Auf Medienseiten kann die Duplikatsuche die regulären Filter vorübergehend ersetzen und wahrscheinliche Duplikate anzeigen (bei den meisten Medien anhand des fingerprint, bei Bildern anhand des Pfads).</p>` },
    'ui.filters.local_ai': { name: 'KI-Hilfe für Filter', content: `<p><b>KI-Hilfe</b> wandelt eine kurze Anfrage in konkrete Filterzeilen um. Alles bleibt auf diesem Computer — keine Cloud-APIs.</p><h3>Vor dem Start</h3><ol><li>Öffnen Sie <b>Einstellungen → Medienverarbeitung → Lokale KI</b>.</li><li>Aktivieren Sie Lokale KI und laden Sie das Modell einmal herunter (~1 GB).</li><li>Warten Sie, bis der Status „heruntergeladen“ oder „geladen“ ist.</li></ol><p>Bis das Modell bereit ist, bleibt die Schaltfläche <b>KI-Hilfe</b> inaktiv.</p><h3>Im Filterbereich</h3><ol><li>Öffnen Sie Filter im Modus <b>Vollständig</b>.</li><li>Geben Sie ein Ziel ein, z. B. <code>rating &gt; 4</code>, <code>favorite</code>, <code>not watched month</code>, <code>1080p</code> oder <code>Tags: name</code>.</li><li>Klicken Sie auf <b>KI-Hilfe</b>, prüfen Sie die vorgeschlagenen Filter und dann <b>Anwenden</b>.</li><li>Klicken Sie auf die Haupt-Schaltfläche <b>Anwenden</b> im Filterbereich, um sie auf die Bibliothek anzuwenden.</li></ol><p>Angeheftete Meta-Felder funktionieren nach Namen (<code>Girls: Lara</code>). Tag-Namen werden beim Anwenden in IDs aufgelöst. Unbekannte Felder oder Tags werden übersprungen. Einrichtungsdetails unter <b>Einstellungen → Lokale KI</b>.</p>` },
    'ui.selection': { name: 'Auswahlmodus', content: `<p>Der Auswahlmodus dient Massenaktionen. Wählen Sie mehrere Mediendateien oder Tags aus und verwenden Sie dann die Aktionen der App-Leiste, um Metadatenwerte zu bearbeiten, nach Tag zu organisieren oder andere Stapelvorgänge auszuführen.</p>` },
    media: { name: 'Medienbibliothek', content: `<p>Medienseiten zeigen Dateien des ausgewählten Medientyps. Sie unterstützen Seitennavigation oder unendliches Scrollen (∞ bei Elemente pro Seite), Filter, Sortierung, Kartenanpassung, Hinzufügen per Drag-and-drop und Schnellaktionen.</p>` },
    'media.adding': { name: 'Medien hinzufügen', content: `<p>Fügen Sie Medien über die App-Leiste auf einer Medienseite hinzu. In Electron können Sie Ordner direkt auswählen, im Browser können Sie Pfade einfügen.</p><p>Der Hinzufügen-Dialog unterstützt Duplikatsprüfung, ausgeschlossene Pfade und optionales Parsen von Tags aus Dateipfaden. Das Hinzufügen startet eine Hintergrundaufgabe, die in der Aufgabenliste sichtbar ist.</p><p>Nach dem Import kann der Ergebnisdialog <b>Hinzugefügte verbessern</b> zeigen — optionale Schritte wie Pfad-Tags, Vorschaugitter, Gesichter, CLIP, Kapitel, nach Tag organisieren und Szenen-Scrape. Nutzen Sie das Hilfe-Symbol neben jedem Kontrollkästchen.</p>` },
    'media.adding.neighbor_tags': { name: 'Tags von ähnlichen Medien', content: `<p>Schlägt Tags von visuell ähnlichen Einträgen in der Bibliothek vor (Nachbarn per Visual Hash / Fingerprint).</p><p>Überschneidungen mit hoher Sicherheit können automatisch angewendet werden; schwächere Vorschläge bleiben zur Prüfung im Ergebnisdialog. Funktioniert am besten, wenn ähnliche Videos bereits gute Tags haben.</p>` },
    'media.adding.blind_faces': { name: 'Tags für unbekannte Gesichter', content: `<p>Nach der Gesichtserkennung können Gruppen ähnlicher unbeschrifteter Gesichter zu neuen Person-Tags werden (<code>Person 1</code>, <code>Person 2</code>, …) und dem Video zugewiesen werden.</p><p>Erfordert eine Personen-Kategorie unter <b>Einstellungen → Wartung → Gesichtserkennung</b>. Benennen Sie diese Tags später auf der Tag-Seite um; fügen Sie Fotos hinzu, wenn künftige Treffer sie wiederverwenden sollen.</p>` },
    'media.adding.chapters': { name: 'Automatische Kapitel', content: `<p>Erkennt Szenenwechsel (und verwandte Hinweise wie Stille/Titel, wenn verfügbar) mit ffmpeg und speichert sie als Kapitelmarken auf der Timeline.</p><p>Vorhandene Auto-Kapitel werden übersprungen, sofern Sie nicht neu erzeugen. Manuelle Lesezeichen und getaggte Marken werden nie entfernt. Später auch unter <b>Einstellungen → Medienverarbeitung</b> möglich.</p>` },
    'media.adding.organize': { name: 'In Tag-Ordner organisieren', content: `<p>Verschiebt die gerade hinzugefügten Dateien in Ordner unter einem gewählten Stamm anhand Ihrer letzten Struktur <b>Nach Tag organisieren</b> (Kategorie-Reihenfolge und Namen).</p><p>Prüfen Sie den Stamm sorgfältig — Dateien werden auf dem Datenträger verschoben und Medienpfade aktualisiert. Später können Sie jede Auswahl auch über die App-Leiste im Auswahlmodus organisieren.</p>` },
    'media.parser': { name: 'Pfad-Tag-Parser', content: `<p>Ist das Tag-Parsen aktiviert, teilt die App Ordner- und Dateinamen an Leerzeichen, Kommas, Unterstrichen, Bindestrichen, Punkten und Klammern und vergleicht die Ausdrücke anschließend mit Tag-Namen und Synonymen.</p><p>Wird eine Übereinstimmung gefunden, wird das Tag der Mediendatei zugewiesen. Längere Tag-Namen haben innerhalb derselben Kategorie Vorrang vor kürzeren Präfixen.</p><p>Der optionale lokale neuronale Parser dient nur dazu, neue Tags aus Pfaden vorzuschlagen, nicht dazu, vorhandene Tags automatisch zuzuweisen.</p><p>Die Parseroptionen werden in den Einstellungen des Metadatenfelds konfiguriert, das als Tag-Kategorie verwendet wird.</p><p>Im Importergebnisdialog führt <b>Automatisch aus Pfaden taggen</b> denselben Parser für die gerade hinzugefügten Dateien aus.</p>` },
    'media.adding.visual_search': { name: 'Index für visuelle Suche', content: `<p>Erstellt einen lokalen CLIP-Embedding-Index für Videos, damit Sie <b>Find scene</b>, semantisch ähnliche Suche und verwandte visuelle Werkzeuge nutzen können.</p><p>Im Import-Ergebnisdialog aktivieren Sie unter Verbessern <b>Suche nach Szenenbeschreibung vorbereiten</b>. Das CLIP-Modell wird einmal (~150 MB) nach Bestätigung heruntergeladen und lokal gespeichert.</p><p>Den Index können Sie später auch unter <b>Einstellungen → Wartung → Semantischer Index CLIP</b> nachziehen. Die Indexierung erzeugt keine Tags aus Frames.</p>` },
    'media.face_recognition': { name: 'Gesichtserkennung', content: `<p>Die Gesichtserkennung findet Gesichter in Videos und kann Personen-Tags automatisch zuweisen. Alles läuft lokal. Das SCRFD-Erkennungsmodell (~16 MB) und das InsightFace-R50-Erkennungsmodell (~170 MB) werden einmal in den Einstellungen oder bei der ersten Erkennung/Registrierung/Zuordnung heruntergeladen, jedoch nur nach Ihrer Bestätigung.</p><h3>Einmalige Einrichtung</h3><ol><li>Öffnen Sie <b>Einstellungen → Verarbeitung & Wartung → Gesichtserkennung</b>.</li><li>Wählen Sie eine <b>Personen</b>-Tag-Kategorie — jede Kategorie, die Personen mit Gesichtsfotos speichert. Jede zu erkennende Person braucht ein Foto auf ihrer Tag-Seite (_main oder _avatar).</li><li>Klicken Sie auf <b>Gesichter aus Fotos merken</b>, damit die App diese Personen lernt.</li><li>Klicken Sie auf <b>Gesichter in Videos finden</b>. Mit Standardeinstellungen läuft die Zuordnung direkt nach der Erkennung und weist Personen-Tags zu.</li></ol><h3>Alltägliche Nutzung</h3><p>Nach der Einrichtung brauchen Sie nicht jedes Mal den vollständigen Assistenten:</p><ul><li>Rechtsklick auf Video → <b>Gesichter erkennen</b>, um dieses Video zu scannen und den Prüfdialog zu öffnen</li><li>Oder die Option im Importergebnisdialog</li><li>Oder erneut einen Bibliotheks-Scan in den Einstellungen starten</li></ul><p>Bibliotheks-Scans speichern Gesichts-Embeddings für die Zuordnung, keine Crop-Galerie. Crop-Vorschauen werden nur für das gerade geprüfte Video erzeugt.</p><p>Wenn Sie neue Personen mit Fotos hinzufügen, führen Sie <b>Gesichter aus Fotos merken</b> erneut aus (oder bauen Sie die Gesichtsbibliothek neu auf) und erkennen/zuordnen dann.</p><h3>Tipps</h3><ul><li>Lassen Sie <b>Direkt nach Gesichtserkennung zuordnen</b> und <b>Tags automatisch anwenden</b> für den einfachsten Ablauf aktiviert.</li><li>Bei Falschzuordnungen erhöhen Sie die Konfidenz unter Erweitert oder verwenden Sie <b>Nur vorschlagen</b>.</li><li>Schritt 5 (manuelle Zuordnung) ist nur nötig, wenn Auto-Match aus ist oder Sie vorhandene Gesichter neu zuordnen möchten.</li></ul>` },
    'media.view': { name: 'Ansicht und Sortierung', content: `<p>Sortieren Sie Medien nach Name, Dateipfad, Datum, Bewertung, integrierten Feldern oder angehefteten Metadatenfeldern. Sortierung, Gruppierung, Aussehen und Filter befinden sich im fixierten <b>Steuerfeld</b> unter der App-Leiste; auf Telefonen werden Sortierung und Gruppierung zu Symbol-Schaltflächen.</p><p>Das Aussehen-Panel steuert Kartengröße, Abstand, Anzeigemodus und Elemente pro Seite. Videoseiten können je nach Einstellung Karten-, Zeilen-, Breitbild- oder Masonry-Ansicht nutzen.</p>` },
    'media.file_paths': { name: 'Dateipfade', content: `<p>Jede Mediendatei speichert Pfad, Erweiterung, Dateinamen und erzeugte Vorschaudaten. Wurden Dateien auf dem Datenträger verschoben, verwenden Sie die Werkzeuge zur Pfadbearbeitung, statt die Bibliothek erneut zu importieren.</p><p>Das Werkzeug zur Massenbearbeitung von Pfaden kann ein Pfadsegment suchen und es in vielen Mediendatensätzen zugleich ersetzen.</p>` },
    tags: { name: 'Tags', content: `<p>Tags sind Werte in Metadatenfeldern vom Typ Tag-Kategorie. Sie können Mediendateien und anderen Tags zugewiesen werden; dadurch lassen sich Beziehungen wie Darsteller → Land oder Film → Schauspieler erstellen.</p>` },
    'tags.categories': { name: 'Tag-Kategorien', content: `<p>Eine Tag-Kategorie wird durch ein Metadatenfeld vom Typ Tag-Kategorie erstellt. Die Kategorieeinstellungen steuern die Sichtbarkeit in der Navigation, integrierte Felder wie Bewertung oder Favorit und die untergeordneten Felder, die an ihren Tag-Seiten angeheftet sind.</p><p>Eine separate Option <b>Marks in player</b> ist nicht nötig — jedes Tag aus jeder Kategorie kann für Player-Markierungen verwendet werden.</p>` },
    'tags.tag_page': { name: 'Tag-Seite', content: `<p>Eine Tag-Seite zeigt einen Tag-Wert und die damit verknüpften Medien. Sind untergeordnete Metadatenfelder angeheftet, kann das Tag auch eigene Bilder, Farbe, Bewertung, Notizen oder andere Werte besitzen.</p>` },
    'tags.session_focus': { name: 'Sitzungsfokus', content: `<p><b>Sitzungsfokus</b> pinnt ein Tag für die aktuelle Browsersitzung, damit Sie Medien schneller taggen können, ohne dasselbe Tag immer wieder zu suchen. Solange der Fokus aktiv ist, erscheint unter der App-Leiste eine Sticky-Fokusleiste.</p><h3>Fokus starten</h3><ul><li>Rechtsklick auf eine Tag-Karte → <b>Focus session</b></li><li>Auf einer Tag-Seite Fokusaktion in der Leiste oder im Kontextmenü</li><li>Rechtsklick auf einen angehefteten Tag-Chip auf einer Medienkarte → <b>Focus session</b></li></ul><p>Mit <b>Clear focus</b> in denselben Menüs oder dem Schließen-Button in der Fokusleiste beenden Sie den Fokus.</p><h3>Fokusleiste</h3><ul><li>Klicken Sie auf den Tag-Chip, um die Tag-Seite zu öffnen</li><li><b>Tagged media</b> öffnet Medien, die das Fokustag bereits haben</li><li><b>Find more to tag</b> öffnet Medien, die das Fokustag noch <i>nicht</i> haben</li></ul><h3>Fokustag anwenden</h3><p>Bei aktivem Fokus enthalten Medien-Kontextmenüs und Auswahlaktionen <b>Add focus tag</b>. Nutzen Sie das für eine Karte oder eine Mehrfachauswahl.</p><p>Der Fokus gilt nur für die aktuelle Sitzung. Schließen des Fensters oder Löschen des Fokus entfernt ihn.</p>` },
    meta: { name: 'Benutzerdefinierte Metadaten', content: `<p>Benutzerdefinierte Metadaten bilden das Datenmodell der App. Erstellen Sie Felder für Informationen, die Sie speichern möchten: Text, Zahlen, Daten, Bewertungen, Kontrollkästchen oder auswählbare Tag-Werte.</p><p>Felder sind Definitionen. Die Werte werden später auf Medienkarten, in Bearbeitungsdialogen oder auf Tag-Seiten eingetragen.</p>` },
    'meta.assign': { name: 'Metadatenfelder anheften', content: `<p>Das Anheften von Metadatenfeldern legt fest, wo eine Felddefinition zum Eintragen von Werten verfügbar wird.</p><p>Der zentrale Ort dafür ist <b>Einstellungen → Bibliothek & Tags → Felder für Medien und Tags</b>. Wechseln Sie zwischen <b>Medientypen</b> und <b>Tag-Kategorien</b>, wählen Sie ein Element in der Liste und ziehen Sie Felder zum Anheften oder Lösen der Fixierung.</p><h3>An Medientypen anheften</h3><p>Heften Sie ein Feld an einen oder mehrere Medientypen, beispielsweise Video. Danach erscheint das Feld auf Medienkarten, im Medienbearbeitungsdialog, in Filtern und in der Sortierung.</p><p>Konfigurieren Sie dies im Bearbeitungsdialog des Metadatenfelds unter <b>Angeheftet</b> oder beim Bearbeiten eines Medientyps unter <b>Einstellungen → Bibliothek & Tags → Medientypen</b>.</p><h3>An Tag-Kategorien anheften</h3><p>Nur Felder vom Typ <b>Tag-Kategorie</b> können untergeordnete Felder an ihre Tag-Kategorie anheften. Ein untergeordnetes Feld wie Land oder Geburtstag, das an die Kategorie Darsteller angeheftet ist, erscheint auf jeder Darsteller-Tag-Seite und im Tag-Bearbeitungsdialog.</p><p>Öffnen Sie das Tag-Kategorie-Feld zur Bearbeitung und verwenden Sie die Registerkarte <b>Untergeordnete Felder</b> im Abschnitt <b>Angeheftet</b> oder <b>Einstellungen → Bibliothek & Tags → Felder für Medien und Tags</b> mit der Ansicht <b>Tag-Kategorien</b>.</p><p><b>Wichtig:</b> Das Lösen einer Fixierung von einem Medientyp oder einer Tag-Kategorie löscht auch alle gespeicherten Werte dieses Felds für betroffene Mediendateien oder Tags.</p>` },
    meta_types: { name: 'Feldtypen', content: `<p>Der Feldtyp bestimmt, wie Werte bearbeitet, angezeigt, gefiltert und sortiert werden. Wählen Sie den kleinsten Typ, der zu den benötigten Daten passt.</p>` },
    'meta_types.tags': { name: 'Tag-Kategorie', content: `<p>Hier erstellen und konfigurieren Sie eine Tag-Kategorie. Eine Seite für diese Kategorie erscheint im Navigationsmenü — fügen Sie die Tags selbst auf dieser Seite hinzu. Geeignet für Genres, Personen, Länder, Studios, Farben oder andere wiederverwendbare Klassifizierungen.</p><p>Tags dieser Kategorie können Player-Markierungen zugewiesen werden, ohne eine spezielle Marks-Option zu aktivieren.</p>` },
    'meta_types.string': { name: 'Text', content: `<p>Textfelder speichern Beschreibungen, Notizen und Freitextwerte. Der Editor beginnt mit einer Zeile und wächst mit dem Text (wie bei Lesezeichen). Sie sind nützlich, wenn ein Wert nicht als Tag wiederverwendet wird.</p>` },
    'meta_types.number': { name: 'Zahl', content: `<p>Zahlenfelder speichern Anzahlen, Größen, Punktwerte oder andere numerische Daten. Sie können in Filtern und bei der Sortierung verwendet werden.</p>` },
    'meta_types.boolean': { name: 'Kontrollkästchen', content: `<p>Kontrollkästchen speichern Ja/Nein-Werte. Verwenden Sie sie für Kennzeichen, die unabhängig von Favoriten oder Lesezeichen sind.</p>` },
    'meta_types.rating': { name: 'Bewertung', content: `<p>Eine Bewertung ist ein numerisches Feld, das als Sterne oder anderes Symbol angezeigt wird. Konfigurieren Sie Maximalwert, Farbe, Symbol und halbe Schritte in den Feldeinstellungen.</p>` },
    'meta_types.date': { name: 'Datum', content: `<p>Datumsfelder speichern Daten wie Veröffentlichungsdatum, Geburtstag, Datum des letzten Ansehens oder Archivierungsdatum. Sie funktionieren gut mit Datumsfiltern.</p>` },
    playlists: { name: 'Wiedergabelisten', content: `<p>MediaChips unterstützt auf der Seite Wiedergabelisten zwei Arten:</p><ul><li><b>Intelligente Wiedergabelisten</b> folgen gespeicherten Filterregeln und aktualisieren sich automatisch, wenn sich Ihre Bibliothek ändert.</li><li><b>Meine Wiedergabelisten</b> speichern eine feste, manuell sortierte Liste der von Ihnen ausgewählten Videos.</li></ul>` },
    'playlists.smart': { name: 'Intelligente Wiedergabelisten', content: `<p>Intelligente Wiedergabelisten sind dynamische Wiedergabewarteschlangen auf Grundlage gespeicherter Filterkriterien. Es sind keine festen Listen: Jedes Video, das den gespeicherten Filtern entspricht, wird aufgenommen; die Anzahl aktualisiert sich beim Hinzufügen, Bearbeiten oder Entfernen von Medien.</p><h3>So erstellen Sie eine intelligente Wiedergabeliste</h3><ol><li>Öffnen Sie eine Medienseite für den Typ <b>Video</b>.</li><li>Öffnen Sie den Filterbereich und fügen Sie die benötigten Bedingungen hinzu: Tags, Bewertung, Favoriten, Dateidaten, angeheftete Metadatenfelder und mehr.</li><li>Wenden Sie die Filter an und prüfen Sie, ob das Ergebnis stimmt.</li><li>Klicken Sie im Filterbereich auf <b>Speichern</b>, geben Sie einen Namen ein und bestätigen Sie.</li><li>Der gespeicherte Filter erscheint auf der Seite Wiedergabelisten unter <b>Intelligente Wiedergabelisten</b>.</li></ol><h3>Wiedergabe</h3><p>Klicken Sie auf eine Karte der intelligenten Wiedergabeliste oder auf die Wiedergabeschaltfläche in der Listenzeile. Die Wiedergabe beginnt mit dem ersten passenden Video und lädt dann die gesamte gefilterte Warteschlange in den Player. Nutzen Sie im Player den Bereich Wiedergabeliste für die Navigation zum vorherigen oder nächsten Video.</p><h3>Kriterien aktualisieren</h3><p>Um die enthaltenen Videos zu ändern, öffnen Sie die Video-Medienseite, laden den gespeicherten Filter über die Filterchips, passen die Bedingungen an und speichern erneut. Gespeicherte Filter mit gleichem Namen für den Medientyp Video werden weiterhin als intelligente Wiedergabelisten angezeigt.</p>` },
    'playlists.manual': { name: 'Manuelle Wiedergabelisten', content: `<p>Manuelle Wiedergabelisten sind gespeicherte Wiedergabewarteschlangen, die Sie selbst zusammenstellen. Erstellen Sie über <b>Neue Playlist hinzufügen</b> eine Liste und fügen Sie dann Videos über die Kontextmenüs der Medienkarten hinzu.</p><p>Eine Wiedergabelistenkarte zeigt Miniaturansichten ihrer ersten Videos. Klicken Sie auf die Miniaturansichten, um die Wiedergabe beim ersten Element zu starten, oder auf den Namen der Wiedergabeliste, um die Liste zu bearbeiten, umzubenennen oder zu exportieren. Der Player verwendet die Wiedergabeliste für die Navigation zum vorherigen und nächsten Video.</p>` },
    markers: { name: 'Markierungen', content: `<p>Markierungen sind gespeicherte Momente aus Videos. Die Seite Markierungen sammelt sie aus der gesamten Bibliothek und zeigt sie als Karten mit unendlichem Scrollen an.</p><p>Im Player können Sie einen Favoriten, ein Lesezeichen (einschließlich Kapitel) erstellen oder <b>jedes Tag aus jeder Kategorie</b> zuweisen. Kehren Sie später von dieser Seite oder über den Markierungsbereich des Players zurück.</p>` },
    player: { name: 'Videoplayer', content: `<p>Der integrierte Player unterstützt Wiedergabesteuerung, Wiedergabelisten, Markierungen, Miniaturansichten, Metadatenbearbeitung und Löschaktionen. Er ist für die Arbeit mit Videodateien im Katalog optimiert, nicht nur zum Ansehen.</p>` },
    'player.formats': { name: 'Unterstützte Formate', content: `<p>Der Player verwendet die Browser-Engine für die direkte Wiedergabe kompatibler Dateien wie MP4 (H.264 + AAC) und WebM (VP8/VP9 + Opus).</p><p>Wenn <strong>Nicht unterstützte Formate transkodieren</strong> aktiviert ist, werden MKV, AVI, WMV, HEVC und andere browserinkompatible Formate während des Ansehens über FFmpeg in kurzen Segmenten live konvertiert. Die Wiedergabe startet üblicherweise innerhalb weniger Sekunden.</p><p><strong>Wichtig:</strong> Die Live-Transkodierung benötigt viel CPU. Schlägt die direkte Wiedergabe fehl und ist die Transkodierung aktiviert, kann die Vorschau beim Überfahren einer Karte einmal den konvertierten Stream versuchen. Öffnen Sie für Formate ohne Vorschau den integrierten Player.</p><h3>Empfohlene direkte Formate</h3><ul><li>MP4 mit H.264-Video und AAC-Audio.</li><li>WebM mit VP8/VP9-Video und Opus-Audio.</li></ul>` },
    'player.hotkeys': { name: 'Tastaturkürzel des Players', content: playerHotkeys.de },
    'player.marks_playlists': { name: 'Markierungen und Wiedergabelisten', content: `<p>Der Player kann die aktuelle Wiedergabeliste und den Markierungsbereich anzeigen. Nutzen Sie Markierungen zum Speichern wichtiger Momente — Favoriten, Lesezeichen/Kapitel oder eine Markierung mit beliebigem Tag — und Wiedergabelisten zur Steuerung der Wiedergabereihenfolge.</p><p>Der aktuelle Frame kann als Miniaturansicht gespeichert werden, und Metadatenwerte lassen sich bearbeiten, ohne den Player zu verlassen.</p>` },
    sets: { name: 'Einstellungen', content: `<p>Die Einstellungen sind in Registerkarten gegliedert: Allgemein, Aussehen, Bibliothek, Dateien, Datenbank, Plugins und Über. Optionen für Videoplayer und Vorschau befinden sich unter Allgemein. Adult-Scraper erscheinen unter Plugins, wenn das Adult-Plugin aktiviert ist.</p>` },
    'settings.general': { name: 'Allgemein', content: `<p>Allgemeine Einstellungen steuern Sprache, Browser-/LAN-Zugriff, Standardfilterverhalten, Ansichtszählung, Tray-Verhalten, Passwortschutz, integrierten Videoplayer, Videokartenvorschauen und optionale Lokale KI. Die lokale Serveradresse auf der Startseite kann für den Zugriff von einem anderen Gerät kopiert werden.</p><p>Aktivieren Sie LAN-Zugriff, um den Katalog von Telefonen im selben Netzwerk zu öffnen; im Browser können Sie MediaChips auch als PWA installieren (Zum Startbildschirm hinzufügen).</p>` },
    'settings.general.app': { name: 'App & Netzwerk', content: `<p>Unter <b>Einstellungen → Allgemein</b> steuern Sie LAN-Zugriff, die lokale Server-URL für andere Geräte und können MediaChips als PWA installieren.</p><p>Siehe auch <b>LAN-Zugriff per Telefon</b> und <b>Als App installieren (PWA)</b>.</p>` },
    'settings.general.lan_phone': { name: 'LAN-Zugriff per Telefon', content: `<p>Aktivieren Sie <b>LAN-Zugriff erlauben</b> unter <b>Einstellungen → Allgemein</b>, um den Katalog von Telefonen im selben Netzwerk zu öffnen. Kopieren Sie die lokale Server-URL von der Startseite oder aus den Allgemeinen Einstellungen in den Telefonbrowser.</p><p>Bei aktiviertem LAN-Zugriff zeigt die Startseite Telefon-Hinweise: installieren/zum Startbildschirm hinzufügen. Wirkt die installierte Hülle veraltet, erzwingen Sie auf dem Telefon ein hartes Neuladen (oder löschen Sie Site-Daten / installieren Sie die PWA neu).</p>` },
    'settings.general.pwa_install': { name: 'Als App installieren (PWA)', content: `<p>Im Browser (nicht in der Desktop-Electron-App) kann sich MediaChips als Progressive Web App registrieren. Verwenden Sie <b>App installieren</b>, wenn der Browser es anbietet, oder Browsermenü → Zum Startbildschirm hinzufügen.</p><p>Für die Installation ist meist HTTPS (oder ein Reverse Proxy) nötig. Bleibt das Telefon nach einem Update auf einer alten UI-Hülle hängen, laden Sie die Seite hart neu oder löschen Sie Site-Daten / installieren Sie die PWA neu.</p>` },
    'settings.general.locale': { name: 'Sprache', content: `<p>Wählen Sie die Oberflächensprache unter <b>Einstellungen → Allgemein</b>. Die Änderung gilt für die gesamte App-Oberfläche und die integrierte Hilfe, wo Übersetzungen vorhanden sind.</p>` },
    'settings.general.login': { name: 'Passwortschutz', content: `<p>Optionale Passwortsperre für die App und die Browseroberfläche. Wenn aktiviert, ist zum Öffnen von MediaChips das hier festgelegte Passwort erforderlich.</p>` },
    'settings.general.player': { name: 'Videoplayer', content: `<p>Die Optionen des integrierten Players finden Sie unter <b>Einstellungen → Wiedergabe</b>: Systemplayer, separates Fenster, Position wiederherstellen, Transkodierung und zugehörige Steuerelemente.</p><p>Siehe auch <b>Unterstützte Formate</b> und <b>Tastaturkürzel des Players</b>.</p>` },
    'settings.general.local_ai': { name: 'Lokale KI', content: `<p>Lokale KI ist ein optionaler Assistent auf dem Gerät (Qwen2.5 1.5B, etwa 1 GB). Antwortet in der Oberflächensprache, nutzt integrierte Dokumentation für How-to-Fragen und ruft nie Cloud-KI-Dienste auf.</p><h3>Einrichtung</h3><ol><li>Öffnen Sie <b>Einstellungen → Verarbeitung & Wartung → Lokale KI</b>.</li><li>Schalten Sie <b>Lokale KI aktivieren</b> ein.</li><li>Klicken Sie auf <b>Modell herunterladen</b> und warten Sie, bis der Status bereit ist.</li></ol><p>Das Laden des Modells benötigt etwa 2–3 GB RAM.</p><h3>Verwendung</h3><ul><li><b>Chat</b> — Hilfemenü → Lokale KI oder <b>Chat öffnen</b> in den Einstellungen, sobald das Modell bereit ist.</li><li><b>Filter</b> — Ziel eingeben und <b>KI-Hilfe</b> nutzen, dann vorgeschlagene Filterzeilen anwenden.</li><li><b>Regex-Builder</b> — Muster anfragen und Vorschlag anwenden oder verwerfen.</li><li><b>Metadaten-Assistenz</b> — optionale Hilfe, wo das Lokale-KI-Panel angezeigt wird.</li></ul><p>Ist <b>KI-Hilfe</b> ausgegraut, ist das Modell noch nicht aktiviert oder heruntergeladen.</p>` },
    'settings.appearance': { name: 'Aussehen', content: `<p>Aussehen-Einstellungen steuern Dunkelmodus, Themenfarben, Karten, Seitenlayout (einschließlich Wiedergabelisten/Markierungen in der Navigation und gespeicherte Filter-Chips), den Schalter <b>detaillierte Übersicht im Bearbeitungsdialog</b>, sichtbare Paginierungsseiten und SFW-Modus. Seitenspezifisches Aussehen wie Kartengröße und Elemente pro Seite kann auch im Steuerfeld auf Medien- und Tag-Seiten geändert werden.</p>` },
    'settings.appearance.theme': { name: 'Dunkelmodus', content: `<p>Wählen Sie helles, dunkles oder System-Theme unter <b>Einstellungen → Aussehen</b>. System folgt der OS-Einstellung.</p>` },
    'settings.appearance.colors': { name: 'Themenfarben', content: `<p>Legen Sie primäre und sekundäre Akzentfarben der Oberfläche unter <b>Einstellungen → Aussehen</b> fest.</p>` },
    'settings.appearance.cards': { name: 'Karten', content: `<p>Kartendichte und welche Felder auf Medien- und Tag-Karten erscheinen. Standardwerte unter <b>Einstellungen → Aussehen</b>; Kartengröße pro Seite auch im Steuerfeld verfügbar.</p>` },
    'settings.appearance.page': { name: 'Seitenlayout', content: `<p>Seitenlayout-Optionen unter <b>Einstellungen → Aussehen</b>:</p><ul><li><b>Gespeicherte Filtersets</b> — Schnell-Anwenden-Chips unter der Seitenüberschrift.</li><li><b>Schnellaktions-Schaltfläche</b> — schwebende Schaltfläche mit Aktionen aus der App-Leiste.</li><li><b>Metadatenfeld-Symbole</b> im Bearbeitungsdialog.</li><li><b>Detaillierte Übersicht im Bearbeitungsdialog</b> — ob die Übersicht aufgeklappt startet.</li><li><b>Kombiniertes Tags-Feld</b> — eine Tag-Eingabe statt eines Felds pro Kategorie.</li><li><b>Symbole in Filter-Chips</b>.</li><li><b>Abstandsgröße</b> zwischen Elementen (XS–XL).</li><li><b>Sichtbare Seiten</b> in der Paginierung (5–15).</li></ul>` },
    'settings.appearance.editing_overview': { name: 'Übersicht im Bearbeitungsdialog', content: `<p>Steuert, ob das Übersichtspanel in Medien-/Tag-Bearbeitungsdialogen aufgeklappt startet. Eingeklappt sehen Sie eine kurze Zusammenfassung und den Ausfüllfortschritt; aufklappen zeigt volle Statistik, Daten und Dateipfad.</p><p>Schalter unter <b>Einstellungen → Aussehen → Seitenlayout</b>. Änderung aus einem Bearbeitungsdialog aktualisiert die globale Einstellung für alle Bearbeitungsdialoge.</p>` },
    'settings.appearance.sfw': { name: 'SFW-Modus', content: `<p>Der SFW-Modus blendet sensible Miniaturansichten aus oder verwischt sie für sichereres Ansehen in gemeinsam genutzten oder öffentlichen Umgebungen. Unter <b>Einstellungen → Aussehen</b>.</p>` },
    'settings.video': { name: 'Video', content: `<p>Optionen für Player und Kartenvorschau finden Sie unter <b>Einstellungen → Allgemein</b>: Systemplayer, separates Fenster, Wiederherstellung der Wiedergabeposition, statische Miniaturansichten, Wiedergabe beim Überfahren, Live-Transkodierung und verwandte Optionen.</p>` },
    'settings.library': { name: 'Bibliothek', content: `<p>Die Bibliothekseinstellungen legen die Struktur des Katalogs fest: benutzerdefinierte Metadatenfelder, Medientypen, Feldfixierung und schnelle Tags aus Pfaden.</p>` },
    'media.types': { name: 'Medientypen', content: `<p>Medientypen gruppieren Dateien nach Erweiterung und bestimmen, welche Metadatenfelder auf ihren Medienseiten verfügbar sind. Video ist der wichtigste unterstützte Typ.</p><p>Öffnen Sie einen Medientyp, um angeheftete Metadatenfelder und seine Sichtbarkeit in der Navigation zu ändern.</p>` },
    'settings.files': { name: 'Dateien', content: `<p>Die Dateieinstellungen verwalten Massenbearbeitung von Pfaden und überwachte Ordner. fingerprint-Backfill, Wiederherstellung fehlender Dateien und Werkzeuge für generierte Vorschauen finden Sie unter <b>Einstellungen → Quellen & Import</b>.</p>` },
    'sets.tools.quick_tags': { name: 'Schnelle Tags', content: `<p>Schnelle Tags analysiert häufige Wörter in Dateipfaden und hilft, Tag-Werte schneller zu erstellen. Das ist nach dem Import einer Bibliothek mit aussagekräftigen Ordner- oder Dateinamen nützlich.</p>` },
    'settings.library.parse_tags': { name: 'Bibliotheks-Tags parsen', content: `<p>Werkzeuge unter <b>Einstellungen → Bibliothek & Tags</b> zum Parsen von Tags aus Datei- und Ordnerpfaden in der gesamten Bibliothek. Nützlich nach dem Import von Medien mit aussagekräftigen Pfadnamen.</p>` },
    'sets.tools.bulk_paths': { name: 'Massenbearbeitung von Pfaden', content: `<p>Die Massenbearbeitung von Pfaden durchsucht Mediendatensätze nach einem Pfadfragment und zeigt die Ersetzung vor dem Anwenden als Vorschau. Verwenden Sie sie nach dem Verschieben eines Ordners oder dem Ändern eines Laufwerkspfads.</p>` },
    'settings.files.folder_tags': { name: 'Ordner-Tags', content: `<p>Weist Tags basierend auf der Ordnerstruktur beim Hinzufügen von Medien zu. Konfigurieren unter <b>Einstellungen → Bibliothek & Tags</b>.</p>` },
    'sets.tools.watched_folders': { name: 'Überwachte Ordner', content: `<p>Überwachte Ordner durchsuchen konfigurierte Ordner automatisch und fügen neue Dateien hinzu. Bei großen Ordnern kann die Suche langsam sein; konfigurieren Sie daher nur Ordner, die Sie tatsächlich überwachen möchten.</p><p>Achten Sie auf Änderungen im Ordner. Neue und verlorene Dateien werden angezeigt. Funktioniert möglicherweise langsam auf schwachen Prozessoren und langsamen Speichermedien mit einer großen Anzahl von Dateien.</p><h3>Was unterscheidet überwachte Ordner vom Durchsuchen von Ordnern?</h3><p>Überwachte Ordner werden auf neue und verlorene Dateien geprüft. Die Ordnerseite und die Ordnerauswahl arbeiten getrennt davon: Sie öffnen nur Orte, auf die MediaChips zugreifen darf. Ein überwachter Ordner ändert diese Orte nicht.</p><p>Welche Orte durchsucht werden können, hängt vom Gerät und von der Konfiguration ab. Die aktuelle Liste finden Sie auf der Ordnerseite und in den Fenstern zur Ordnerauswahl.</p><p>In Docker sind das die unter <code>/media</code> eingebundenen oder in <code>MEDIA_CHIPS_MEDIA_ROOTS</code> angegebenen Ordner.</p>` },
    'settings.files.content_hash': { name: 'Duplikat-Fingerprints', content: `<p>Siehe <b>Datenbank → Dedup-Fingerprints</b>. Hybride fingerprints haben die früheren getrennten Werkzeuge für Inhalts-Hash und oshash ersetzt.</p>` },
    'database.fingerprint': { name: 'Dedup-Fingerprints', content: `<p>Der fingerprint-Backfill ergänzt hybride fingerprints zur Duplikaterkennung: oshash für Videos und große Dateien, SHA-256 für kleinere Medien, die keine Videos sind. Neue Dateien erhalten beim Import normalerweise fingerprints; führen Sie den Backfill für ältere Medien aus. fingerprints werden auch für Szenenabgleich und die Wiederherstellung verschobener Dateien verwendet.</p>` },
    'database.video_codec': { name: 'Video-Codec-Backfill', content: `<p>Scannt Videos, um Codec-Metadaten für Filter und Player-Entscheidungen zu speichern. Ausführen unter <b>Einstellungen → Bibliothek & Tags</b> für ältere Medien ohne Codec-Info.</p>` },
    'settings.files.find_missing': { name: "Pfade verschobener Dateien wiederherstellen", content: `<p>Durchsucht Ordner auf verbundenen Laufwerken nach Dateien, die Medien mit fehlerhaften Pfaden in der Datenbank entsprechen. Starke Übereinstimmungen verwenden gespeicherte Hashes/fingerprints; Größenübereinstimmungen erfordern zusätzlich einen passenden Dateinamen.</p>` },
    'settings.files.generated_previews': { name: 'Generierte Vorschauen', content: `<p>Erzeugen oder löschen Sie auf dem Datenträger gespeicherte Vorschauminiaturen, Raster und Markierungsbilder für Videos in der Datenbank. Die Erzeugung erfolgt als Hintergrundaufgabe. Werkzeuge zum Erzeugen und Löschen von Bildminiaturen befinden sich ebenfalls unter <b>Einstellungen → Wartung</b>.</p>` },
    'settings.files.image_thumbs': { name: 'Bildminiaturen', content: `<p>Erzeugt Miniaturansichten für Bild-Medientypen. Erzeugung als Hintergrundaufgabe aus <b>Einstellungen → Bibliothek & Tags</b>.</p>` },
    'settings.files.detect_faces': { name: 'Gesichtserkennung', content: `<p>Einstieg unter <b>Einstellungen → Bibliothek & Tags</b> für Gesichtserkennung und -zuordnung. Vollständiger Artikel <b>Gesichtserkennung</b> für Einrichtung und Alltag.</p>` },
    'settings.files.clear_generated': { name: 'Generierte Bilder löschen', content: `<p>Entfernt erzeugte Vorschauen und Miniaturansichten vom Datenträger, um Backups zu verkleinern. Später unter <b>Einstellungen → Wartung</b> neu erzeugbar.</p>` },
    'settings.database.library_reset': { name: 'Bibliothek zurücksetzen', content: `<p>Unter <b>Einstellungen → Wartung</b> leert „Bibliothek zurücksetzen“ Medien nach Typ (oder alle) und Tags nach Kategorie (oder alle Tags und Kategorien). Das ist nicht der Papierkorb: Standard ist Verschieben in den Papierkorb, optional endgültig. Dateilöschung gilt nur für Medien. Medientypen, andere Felder, verbleibende Zuordnungen und Datenbankeinstellungen bleiben.</p>` },
    'sets.tools.video_preview': { name: 'Videovorschau', content: `<p>Videovorschauen umfassen statische Miniaturansichten, Vorschauraster, Frames beim Überfahren der Zeitleiste aus dem Raster-Sprite und Wiedergabe beim Überfahren. Die Erzeugung erfolgt als Hintergrundaufgabe, und Karten werden aktualisiert, sobald die Vorschauen bereit sind.</p><p>Wenn die große Vorschau aktiviert ist, klicken Sie mit der rechten Maustaste auf die vergrößerte Vorschau, um den aktuellen Frame als Video-Miniaturansicht festzulegen.</p><p>Das Löschen erzeugter Bilder kann die Backup-Größe reduzieren, die Vorschauen müssen anschließend jedoch erneut erzeugt werden.</p>` },
    'settings.plugins': { name: 'Plugins', content: `<p>Die Registerkarte Plugins listet installierte und mitgelieferte Plugins auf, ermöglicht deren Aktivierung oder Deaktivierung und kann Pakete aus einer zip-Datei oder einem Ordner installieren. Store-Builds werden möglicherweise ohne Adult ausgeliefert; laden Sie die Adult-zip-Datei von mediachips.app herunter und installieren Sie sie hier.</p><p>Ist das Adult-Plugin aktiviert, erscheinen seine Scraper-Einstellungen auf dieser Registerkarte.</p>` },
    'settings.plugins.list': { name: 'Installierte Plugins', content: `<p>Installierte Plugins aktivieren oder deaktivieren und Pakete aus zip oder Ordner unter <b>Einstellungen → Plugins</b> installieren.</p>` },
    data_scraper: { name: 'Daten-Scraper', content: `<p>Adult-Scraper (Darstellerinformationen und Szenenabgleich) werden durch das optionale Adult-Plugin unter <b>Einstellungen → Bibliothek & Tags</b> bereitgestellt. Geben Sie einen ThePornDB API-Schlüssel ein, ordnen Sie Metadatenfelder zu und starten Sie den Scraper über ein Darsteller-Tag oder ein Video.</p><p><b>Darsteller:</b> Erstellen Sie ein Feld vom Typ Tag-Kategorie, heften Sie Felder an, die Scraper-Werte erhalten sollen, konfigurieren Sie die Zuordnung, öffnen Sie ein Darsteller-Tag und klicken Sie auf <b>Daten scrapen</b>.</p><p><b>Szenen:</b> Videos benötigen fingerprints (oshash). Verwenden Sie Szene suchen / automatisches Scrapen über ein Video oder Stapelaktionen, um nach fingerprint oder Titel abzugleichen. Übertragen Sie dann Tags, Poster und optional Markierungen des Players.</p>` },
    database: { name: 'Datenbank', content: `<p>Die Datenbankeinstellungen verwalten lokale Datenbanken, Backups, den App-Datenordner und Wartungswerkzeuge: fingerprint-Backfill, Video-Codec-Backfill, Suche nach fehlenden Dateien sowie Erzeugen oder Löschen von Vorschaubildern.</p>` },
    'database.open_folder': { name: 'Datenordner öffnen', content: `<p>Öffnet das Anwendungsdatenverzeichnis mit Datenbanken und erzeugten Dateien. Verfügbar unter <b>Einstellungen → Wartung</b>.</p>` },
    'database.add': { name: 'Datenbank hinzufügen', content: `<p>Sie können mehrere Datenbanken erstellen und zwischen ihnen wechseln. Das ist für getrennte Bibliotheken oder zum Testen einer neuen Struktur nützlich, ohne den Hauptkatalog zu ändern.</p>` },
    'database.backups': { name: 'Backups verwalten', content: `<p>Backups schützen den aktuellen Zustand der Datenbank. Erstellen Sie vor großen Importen, Massenbearbeitungen, Wiederherstellungen oder Experimenten mit der Metadatenstruktur ein Backup.</p>` },
    'database.backups.create': { name: 'Backups erstellen', content: `<p>Ein Backup speichert Datenbankdaten und abhängig von den Einstellungen erzeugte Bilder. Entfernen Sie erzeugte Vorschauen vorher, wenn Sie ein kleineres Archiv benötigen.</p>` },
    'database.backups.restore': { name: 'Backups wiederherstellen', content: `<p>Die Wiederherstellung ersetzt die aktuelle Datenbank. Erstellen Sie zunächst ein Backup des aktuellen Zustands, wenn Sie möglicherweise zu ihm zurückkehren möchten.</p>` },
    'settings.about': { name: 'Über und Registrierung', content: `<p>Die Registerkarte Über enthält App-Informationen und den Registrierungsstatus. Ist die App nicht registriert, können Einschränkungen gelten, etwa für die Anzahl der pro Seite angezeigten Elemente.</p>` },
  },
  fr: {
    app: { name: 'Application', content: `<p>MediaChips est un catalogue multimédia local. Il stocke votre base de données localement, fonctionne via une interface de navigateur et peut diffuser des médias depuis l’adresse du serveur local affichée sur la page d’accueil.</p><p>L’application est organisée autour des fichiers multimédias, des champs de métadonnées personnalisés, des valeurs d’étiquettes, des filtres, des listes de lecture et du lecteur vidéo intégré.</p>` },
    'app.first_launch': { name: 'Premier lancement', content: `<p>Pour une première configuration efficace :</p><ol><li>Ouvrez <b>Paramètres → Bibliothèque</b> et créez les champs de métadonnées nécessaires.</li><li>Créez au moins un champ de type <b>Catégorie d’étiquettes</b> si vous souhaitez utiliser des catégories d’étiquettes.</li><li>Dans le même onglet, ouvrez <b>Types de médias</b> et épinglez des champs au type de média Vidéo.</li><li>Ouvrez une page de médias et ajoutez des fichiers ou des dossiers.</li><li>Utilisez les filtres, les paramètres d’affichage et les onglets enregistrés pour organiser la bibliothèque.</li></ol>` },
    'app.core_concepts': { name: 'Concepts fondamentaux', content: `<p>Les <b>médias</b> sont les fichiers de la bibliothèque. Les <b>types de médias</b> définissent quelles extensions vont ensemble.</p><p>Les <b>métadonnées personnalisées</b> définissent le modèle de données. Un <b>champ de métadonnées</b> est une définition, et une <b>valeur de métadonnées</b> est ce que vous renseignez pour un fichier multimédia ou une étiquette.</p><p>Un champ de type <b>Catégorie d’étiquettes</b> crée une catégorie d’étiquettes. Ses étiquettes peuvent être attribuées aux médias et à d’autres étiquettes.</p>` },
    ui: { name: 'Interface utilisateur', content: `<p>L'interface est organisée autour du menu de navigation, de la barre d'application, du <b>panneau de contrôle</b> fixe sur les pages d'éléments, du tiroir de filtres et des onglets facultatifs. Sur ordinateur, les pages de médias et d'étiquettes utilisent une <b>disposition navigateur</b> à trois panneaux (barre latérale, grille, Inspecteur). La plupart des actions sont disponibles depuis la barre d'application, le panneau de contrôle ou les menus contextuels des éléments.</p>` },
    'ui.menu': { name: 'Menu', content: `<p>Le menu de navigation est regroupé en <b>Bibliothèque</b> (Accueil, types de médias, Listes de lecture et Repères facultatifs), <b>Étiquettes</b> (catégories d’étiquettes ; les éléments masqués sont sous un volet repliable) et <b>Système</b> (Paramètres).</p><p>Les liens de types de médias ouvrent les pages de médias. Les liens de catégories d’étiquettes ouvrent les pages des valeurs d’étiquettes des champs de type Catégorie d’étiquettes. La visibilité des listes de lecture et des repères dans le menu se règle dans <b>Paramètres → Apparence</b>.</p>` },
    'ui.useToolbarStore': { name: 'Barre d’outils', content: `<p>La barre d'application change selon la page actuelle. Sur les pages de médias et d'étiquettes, elle conserve les actions <b>ajouter</b>, <b>sélectionner</b>, <b>onglets</b> et <b>aléatoire</b>.</p><p>Tri, apparence et filtres pour les pages d'éléments se trouvent dans le <b>panneau de contrôle</b> fixe sous la barre d'application. Le panneau d'apparence modifie la taille des cartes, l'espacement, le mode d'affichage et les <b>éléments par page</b> (25, 50, 75, 99 ou ∞ pour défilement infini) de la page actuelle.</p>` },
    'ui.control_deck': { name: 'Panneau de contrôle', content: `<p>Chaque page d'éléments médias et étiquettes a un <b>panneau de contrôle</b> fixe sous la barre d'application. Il affiche le titre, le nombre d'éléments, le tri, le regroupement, l'édition des champs épinglés, l'apparence et les filtres. Le panneau reste visible en faisant défiler.</p><p>Tri et regroupement s'ouvrent en champs complets sur ordinateur. Sur téléphone, ils se réduisent à des boutons icônes pour tenir sur une ligne. L'apparence modifie taille des cartes, espacement, mode d'affichage et éléments par page. Les filtres se déploient dans le panneau.</p>` },
    'ui.browser_layout': { name: 'Disposition navigateur', content: `<p>Sur ordinateur, les pages médias et étiquettes utilisent toujours une disposition navigateur à trois panneaux : barre latérale gauche (bibliothèque et étiquettes), grille centrale et <b>Inspecteur</b> à droite. Cliquez sur une carte pour l'inspecter ; double-cliquez pour éditer. Le basculement de disposition classique a été supprimé.</p><p>Replier ou déplier la barre latérale et l'inspecteur avec leurs boutons. La barre latérale des étiquettes prend en charge la recherche, l'expansion/réduction des catégories et la création d'étiquette depuis la recherche.</p>` },
    'ui.edit_dialogs': { name: 'Dialogues d’édition', content: `<p>Les dialogues d'édition médias et étiquettes utilisent un en-tête compact et des contrôles plus denses. Le panneau média gauche affiche la miniature ou l'aperçu vidéo avec les actions d'édition en dessous.</p><p>Le bloc d'aperçu (infos fichier ou étiquette, dates, chemin, complétion) peut se réduire à une ligne de résumé. Utilisez <b>Paramètres → Apparence → Aperçu détaillé dans le dialogue d'édition</b> ou basculez depuis l'en-tête de l'aperçu. Options associées : icônes de champs meta et saisie mixte d'étiquettes dans la même section Apparence.</p>` },
    'ui.tabs': { name: 'Onglets', content: `<p>Les onglets permettent de garder ouvertes des pages importantes de médias, d’étiquettes et de filtres. Utilisez le bouton d’onglet de la barre d’outils pour enregistrer l’état actuel de la page et y revenir plus tard.</p>` },
    'ui.filters': { name: 'Filtres', content: `<p>Le panneau de filtres permet de combiner des conditions sur les données de fichier, les champs intégrés, les champs de métadonnées épinglés et les valeurs d’étiquettes. Les filtres peuvent être activés, désactivés, supprimés, enregistrés et chargés. Les conditions d’étiquettes peuvent utiliser le mode <b>uniquement</b> pour exiger une correspondance exclusive.</p><p>Sur les pages de médias, le détecteur de doublons peut temporairement remplacer les filtres habituels et afficher les fichiers probablement dupliqués (par fingerprint pour la plupart des médias, par chemin pour les images).</p>` },
    'ui.filters.local_ai': { name: 'Aide IA pour les filtres', content: `<p><b>Aide IA</b> transforme une courte demande en lignes de filtres concrètes. Tout reste sur cet ordinateur — pas d'API cloud.</p><h3>Avant de commencer</h3><ol><li>Ouvrez <b>Paramètres → Traitement des médias → IA locale</b>.</li><li>Activez l'IA locale et téléchargez le modèle une fois (~1 Go).</li><li>Attendez que le statut soit téléchargé ou chargé.</li></ol><p>Tant que le modèle n'est pas prêt, le bouton <b>Aide IA</b> reste inactif.</p><h3>Dans le panneau de filtres</h3><ol><li>Ouvrez les filtres en mode <b>Complet</b>.</li><li>Saisissez un objectif, par ex. <code>rating &gt; 4</code>, <code>favorite</code>, <code>not watched month</code>, <code>1080p</code> ou <code>Tags: name</code>.</li><li>Cliquez sur <b>Aide IA</b>, vérifiez les filtres suggérés, puis <b>Appliquer</b>.</li><li>Cliquez sur le bouton principal <b>Appliquer</b> du panneau de filtres pour les exécuter sur la bibliothèque.</li></ol><p>Les champs meta épinglés fonctionnent par nom (<code>Girls: Lara</code>). Les noms d'étiquettes deviennent des ID à l'application. Champs ou étiquettes inconnus ignorés. Détails dans <b>Paramètres → IA locale</b>.</p>` },
    'ui.selection': { name: 'Mode sélection', content: `<p>Le mode sélection sert aux actions groupées. Sélectionnez plusieurs fichiers multimédias ou étiquettes, puis utilisez les actions de la barre d’application pour modifier des valeurs de métadonnées, organiser par étiquette ou réaliser d’autres opérations par lot.</p>` },
    media: { name: 'Bibliothèque multimédia', content: `<p>Les pages de médias affichent les fichiers du type de média sélectionné. Elles prennent en charge la pagination ou le défilement infini (∞ dans éléments par page), les filtres, le tri, la personnalisation des cartes, l’ajout par glisser-déposer et les actions rapides.</p>` },
    'media.adding': { name: 'Ajouter des médias', content: `<p>Ajoutez des médias depuis la barre d’application d’une page de médias. Dans Electron, vous pouvez choisir directement des dossiers ; dans le navigateur, vous pouvez coller des chemins.</p><p>La boîte de dialogue d’ajout prend en charge la recherche de doublons, les chemins exclus et l’analyse facultative d’étiquettes depuis les chemins de fichiers. L’ajout lance une tâche en arrière-plan visible dans la liste des tâches.</p><p>Quand l’importation est terminée, le dialogue de résultat peut afficher <b>Améliorer les ajouts</b> — étapes facultatives : étiquettes de chemin, grilles d’aperçu, visages, CLIP, chapitres, organisation par étiquette et scrape de scènes. Utilisez l’icône d’aide à côté de chaque case.</p>` },
    'media.adding.neighbor_tags': { name: 'Étiquettes depuis des médias similaires', content: `<p>Suggère des étiquettes à partir d’éléments déjà présents et visuellement similaires (voisins par visual hash / fingerprint).</p><p>Les chevauchements à haute confiance peuvent être appliqués automatiquement ; les suggestions plus faibles restent à vérifier dans le dialogue de résultat. Fonctionne mieux lorsque des vidéos similaires ont déjà de bonnes étiquettes.</p>` },
    'media.adding.blind_faces': { name: 'Étiquettes pour visages inconnus', content: `<p>Après la détection de visages, des groupes de visages similaires non étiquetés peuvent devenir de nouvelles étiquettes Person (<code>Person 1</code>, <code>Person 2</code>, …) et être appliqués à la vidéo.</p><p>Nécessite une catégorie de personnes dans <b>Paramètres → Maintenance → Reconnaissance faciale</b>. Renommez ensuite ces étiquettes sur leur page ; ajoutez des photos si vous voulez que les correspondances futures les réutilisent.</p>` },
    'media.adding.chapters': { name: 'Chapitres automatiques', content: `<p>Détecte les coupes de scène (et des indices associés comme silence/titres, lorsqu’ils sont disponibles) avec ffmpeg et les enregistre comme marques de chapitre sur la timeline.</p><p>Les chapitres automatiques existants sont ignorés sauf si vous régénérez. Les favoris manuels et les marques étiquetées ne sont jamais supprimés. Vous pouvez aussi le lancer plus tard depuis <b>Paramètres → Traitement des médias</b>.</p>` },
    'media.adding.organize': { name: 'Organiser en dossiers d’étiquettes', content: `<p>Déplace les fichiers venant d’être ajoutés vers des dossiers sous une racine choisie, selon votre dernière structure <b>Organiser par étiquette</b> (ordre des catégories et noms).</p><p>Vérifiez bien la racine — les fichiers sont déplacés sur le disque et les chemins des médias sont mis à jour. Vous pouvez aussi organiser toute sélection plus tard depuis la barre d’application en mode sélection.</p>` },
    'media.parser': { name: 'Analyseur d’étiquettes de chemin', content: `<p>Lorsque l’analyse des étiquettes est activée, l’application sépare les noms de dossiers et de fichiers selon les espaces, les virgules, les traits de soulignement, les tirets, les points et les parenthèses, puis compare les expressions aux noms et synonymes d’étiquettes.</p><p>Si une correspondance est trouvée, l’étiquette est attribuée au fichier multimédia. Les noms d’étiquettes plus longs sont prioritaires sur les préfixes plus courts dans une même catégorie.</p><p>L’analyseur neuronal local facultatif sert uniquement à suggérer de nouvelles étiquettes à partir des chemins, et non à attribuer automatiquement des étiquettes existantes.</p><p>Les options de l’analyseur se configurent dans les paramètres du champ de métadonnées utilisé comme catégorie d’étiquettes.</p><p>Dans le dialogue de résultat d’importation, <b>Étiqueter automatiquement depuis les chemins</b> lance le même analyseur pour les fichiers venant d’être ajoutés.</p>` },
    'media.adding.visual_search': { name: 'Index de recherche visuelle', content: `<p>Construit un index local d'embeddings CLIP pour les vidéos afin d'utiliser <b>Find scene</b>, la recherche sémantiquement similaire et les outils visuels associés.</p><p>Dans le dialogue de résultat d'import, activez <b>Préparer la recherche de scènes par description</b> dans Améliorer. Le modèle CLIP se télécharge une fois (~150 MB) après confirmation et reste sur cet ordinateur.</p><p>Vous pouvez aussi compléter l'index plus tard depuis <b>Paramètres → Maintenance → Index sémantique CLIP</b>. L'indexation ne crée pas d'étiquettes à partir des images.</p>` },
    'media.face_recognition': { name: 'Reconnaissance faciale', content: `<p>La reconnaissance faciale trouve des visages dans les vidéos et peut attacher automatiquement des étiquettes de personnes. Tout fonctionne localement. Le modèle de détection SCRFD (~16 Mo) et le modèle de reconnaissance InsightFace R50 (~170 Mo) se téléchargent une fois depuis les paramètres ou à la première détection/inscription/correspondance, uniquement après votre confirmation.</p><h3>Configuration initiale</h3><ol><li>Ouvrez <b>Paramètres → Traitement et maintenance → Reconnaissance faciale</b>.</li><li>Choisissez une catégorie d'étiquettes <b>personnes</b> — toute catégorie stockant des personnes avec photos de visage. Chaque personne à reconnaître a besoin d'une photo sur sa page d'étiquette (_main ou _avatar).</li><li>Cliquez sur <b>Mémoriser les visages des photos</b> pour que l'app apprenne ces personnes.</li><li>Cliquez sur <b>Trouver des visages dans les vidéos</b>. Avec les réglages par défaut, la correspondance s'exécute juste après la détection et applique les étiquettes de personnes.</li></ol><h3>Usage quotidien</h3><p>Après la configuration, vous n'avez pas besoin de l'assistant complet à chaque fois :</p><ul><li>Clic droit sur une vidéo → <b>Détecter les visages</b> pour analyser cette vidéo et ouvrir le dialogue de révision</li><li>Ou l'option dans le dialogue de résultat d'importation</li><li>Ou relancer une analyse de bibliothèque depuis Paramètres</li></ul><p>Les analyses de bibliothèque stockent des embeddings faciaux pour la correspondance, pas une galerie de recadrages. Les aperçus de recadrage ne sont générés que pour la vidéo en cours de révision.</p><p>Quand vous ajoutez de nouvelles personnes avec photos, relancez <b>Mémoriser les visages des photos</b> (ou reconstruisez la bibliothèque de visages), puis détectez/correspondez.</p><h3>Conseils</h3><ul><li>Gardez <b>Correspondre juste après la détection</b> et <b>Appliquer les étiquettes automatiquement</b> activés pour le flux le plus simple.</li><li>En cas de fausses correspondances, augmentez la confiance dans Avancé ou utilisez <b>Suggérer seulement</b>.</li><li>L'étape 5 (correspondance manuelle) n'est nécessaire que si la correspondance auto est désactivée ou pour remapper des visages existants.</li></ul>` },
    'media.view': { name: 'Affichage et tri', content: `<p>Utilisez le tri pour ordonner les médias par nom, chemin, date, note, champs intégrés ou champs de métadonnées épinglés. Tri, regroupement, apparence et filtres sont sur le <b>panneau de contrôle</b> fixe sous la barre d'application ; sur téléphone, tri et regroupement deviennent des boutons icônes.</p><p>Le panneau d'apparence contrôle la taille des cartes, l'espacement, le mode d'affichage et les éléments par page. Les pages vidéo peuvent utiliser cartes, lignes, image large ou masonry selon les paramètres.</p>` },
    'media.file_paths': { name: 'Chemins de fichiers', content: `<p>Chaque fichier multimédia enregistre un chemin, une extension, un nom de fichier et des données d’aperçu générées. Si les fichiers sont déplacés sur le disque, utilisez les outils de modification des chemins plutôt que de réimporter la bibliothèque.</p><p>L’outil de modification groupée des chemins peut rechercher un segment de chemin et le remplacer simultanément dans de nombreux enregistrements multimédias.</p>` },
    tags: { name: 'Étiquettes', content: `<p>Les étiquettes sont des valeurs de champs de métadonnées de type Catégorie d’étiquettes. Elles peuvent être attribuées aux fichiers multimédias et à d’autres étiquettes, ce qui permet de créer des relations comme interprète → pays ou film → acteur.</p>` },
    'tags.categories': { name: 'Catégories d’étiquettes', content: `<p>Une catégorie d’étiquettes est créée par un champ de métadonnées de type Catégorie d’étiquettes. Les paramètres de la catégorie contrôlent sa visibilité dans la navigation, la présence de champs intégrés comme la note ou le favori, et les champs enfants épinglés à ses pages d’étiquettes.</p><p>L’option séparée <b>Marks in player</b> n’est plus nécessaire — toute étiquette de toute catégorie peut servir pour les repères du lecteur.</p>` },
    'tags.tag_page': { name: 'Page d’étiquette', content: `<p>Une page d’étiquette affiche une valeur d’étiquette et les médias qui lui sont liés. Si des champs de métadonnées enfants sont épinglés, l’étiquette peut également posséder ses propres images, couleur, note, remarques ou autres valeurs.</p>` },
    'tags.session_focus': { name: 'Focus de session', content: `<p>Le <b>focus de session</b> épingle une étiquette pour la session actuelle afin de taguer les médias plus vite, sans rechercher la même étiquette à chaque fois. Une barre sticky apparaît sous la barre d’application tant que le focus est actif.</p><h3>Démarrer le focus</h3><ul><li>Clic droit sur une carte d’étiquette → <b>Focus session</b></li><li>Sur une page d’étiquette, utilisez l’action focus dans la barre ou le menu contextuel</li><li>Clic droit sur une puce d’étiquette épinglée sur une carte média → <b>Focus session</b></li></ul><p>Choisissez <b>Clear focus</b> dans les mêmes menus, ou le bouton fermer de la barre de focus, pour arrêter.</p><h3>Barre de focus</h3><ul><li>Cliquez sur la puce pour ouvrir la page de l’étiquette</li><li><b>Tagged media</b> ouvre les médias qui ont déjà l’étiquette de focus</li><li><b>Find more to tag</b> ouvre les médias qui n’ont <i>pas encore</i> cette étiquette</li></ul><h3>Appliquer l’étiquette de focus</h3><p>Pendant le focus, les menus contextuels média et les actions de sélection proposent <b>Add focus tag</b>. Utilisez-le sur une carte ou une sélection multiple.</p><p>Le focus ne dure que pour la session courante. Fermer la fenêtre ou effacer le focus le supprime.</p>` },
    meta: { name: 'Métadonnées personnalisées', content: `<p>Les métadonnées personnalisées constituent le modèle de données de l’application. Créez des champs pour les informations à enregistrer : texte, nombres, dates, notes, cases à cocher ou valeurs d’étiquettes sélectionnables.</p><p>Les champs sont des définitions. Les valeurs sont renseignées plus tard sur les cartes de médias, dans les boîtes de dialogue de modification ou sur les pages d’étiquettes.</p>` },
    'meta.assign': { name: 'Épingler des champs de métadonnées', content: `<p>L’épinglage (l’attachement) de champs de métadonnées détermine où une définition de champ devient disponible pour saisir des valeurs.</p><p>L’endroit principal pour gérer l’épinglage est <b>Paramètres → Bibliothèque et tags → Champs des médias et des tags</b>. Basculez entre <b>Types de médias</b> et <b>Catégories d’étiquettes</b>, sélectionnez un élément dans la liste et faites glisser les champs pour les épingler ou les désépingler.</p><h3>Épingler aux types de médias</h3><p>Attachez un champ à un ou plusieurs types de médias, par exemple Vidéo. Après l’épinglage, le champ apparaît sur les cartes de médias, dans la boîte de dialogue de modification, les filtres et le tri.</p><p>Configurez cela dans la boîte de dialogue de modification du champ de métadonnées, sous <b>Épinglé</b>, ou dans <b>Paramètres → Bibliothèque et tags → Types de médias</b> lors de la modification d’un type de média.</p><h3>Épingler aux catégories d’étiquettes</h3><p>Seuls les champs de type <b>Catégorie d’étiquettes</b> peuvent avoir des champs enfants épinglés à leur catégorie d’étiquettes. Un champ enfant tel que Pays ou Date de naissance, épinglé à la catégorie Interprètes, apparaît sur chaque page d’étiquette d’interprète et dans la boîte de dialogue de modification d’étiquette.</p><p>Ouvrez le champ Catégorie d’étiquettes pour le modifier et utilisez l’onglet <b>Champs enfants</b> de la section <b>Épinglé</b>, ou utilisez <b>Paramètres → Bibliothèque et tags → Champs des médias et des tags</b> avec l’affichage <b>Catégories d’étiquettes</b>.</p><p><b>Important :</b> retirer l’épinglage d’un type de média ou d’une catégorie d’étiquettes supprime également toutes les valeurs enregistrées de ce champ pour les fichiers multimédias ou étiquettes concernés.</p>` },
    meta_types: { name: 'Types de champs', content: `<p>Le type de champ contrôle la manière dont les valeurs sont modifiées, affichées, filtrées et triées. Choisissez le type le plus simple qui corresponde aux données nécessaires.</p>` },
    'meta_types.tags': { name: 'Catégorie d’étiquettes', content: `<p>Vous créez et configurez ici une catégorie d’étiquettes. Une page pour cette catégorie apparaît dans le menu de navigation : ajoutez les étiquettes elles-mêmes sur cette page. Utilisez-la pour les genres, les personnes, les pays, les studios, les couleurs ou toute classification réutilisable.</p><p>Les étiquettes de cette catégorie peuvent être liées aux repères du lecteur sans activer une option spéciale.</p>` },
    'meta_types.string': { name: 'Texte', content: `<p>Les champs de texte stockent des descriptions, des remarques et des valeurs libres. L’éditeur commence sur une ligne et s’agrandit avec le texte (comme les signets). Ils sont utiles lorsque la valeur ne doit pas être réutilisée comme étiquette.</p>` },
    'meta_types.number': { name: 'Nombre', content: `<p>Les champs numériques stockent des comptes, tailles, scores ou toute autre donnée numérique. Ils peuvent être utilisés dans les filtres et le tri.</p>` },
    'meta_types.boolean': { name: 'Case à cocher', content: `<p>Les cases à cocher stockent des valeurs oui/non. Utilisez-les pour des indicateurs indépendants des favoris ou des signets.</p>` },
    'meta_types.rating': { name: 'Note', content: `<p>La note est un champ numérique affiché sous forme d’étoiles ou d’une autre icône. Configurez la valeur maximale, la couleur, l’icône et les demi-pas dans les paramètres du champ.</p>` },
    'meta_types.date': { name: 'Date', content: `<p>Les champs de date stockent des dates telles que la date de sortie, la date de naissance, la dernière date de visionnage ou la date d’archivage. Ils fonctionnent bien avec les filtres de dates.</p>` },
    playlists: { name: 'Listes de lecture', content: `<p>MediaChips propose deux types de listes de lecture sur la page Listes de lecture :</p><ul><li>Les <b>listes de lecture intelligentes</b> suivent des règles de filtres enregistrées et se mettent à jour automatiquement lorsque votre bibliothèque change.</li><li>Les <b>mes listes de lecture</b> enregistrent une liste fixe de vidéos que vous choisissez et ordonnez manuellement.</li></ul>` },
    'playlists.smart': { name: 'Listes de lecture intelligentes', content: `<p>Les listes de lecture intelligentes sont des files de lecture dynamiques basées sur des critères de filtrage enregistrés. Ce ne sont pas des listes fixes : chaque vidéo correspondant aux filtres enregistrés est incluse, et le nombre se met à jour lorsque vous ajoutez, modifiez ou supprimez des médias.</p><h3>Créer une liste de lecture intelligente</h3><ol><li>Ouvrez une page de médias de type <b>Vidéo</b>.</li><li>Ouvrez le panneau de filtres et ajoutez les conditions souhaitées : étiquettes, note, favoris, données de fichier, champs de métadonnées épinglés et autres.</li><li>Appliquez les filtres et vérifiez que le résultat est correct.</li><li>Cliquez sur <b>Enregistrer</b> dans le panneau de filtres, saisissez un nom et confirmez.</li><li>Le filtre enregistré apparaît sur la page Listes de lecture dans <b>Listes de lecture intelligentes</b>.</li></ol><h3>Lecture</h3><p>Cliquez sur une carte de liste de lecture intelligente ou sur le bouton de lecture de la ligne. La lecture commence avec la première vidéo correspondante, puis la file filtrée complète est chargée dans le lecteur. Utilisez le panneau de liste de lecture du lecteur pour passer à la vidéo précédente ou suivante.</p><h3>Mettre à jour les critères</h3><p>Pour modifier les vidéos incluses, ouvrez la page de médias vidéo, chargez le filtre enregistré depuis les puces de filtres, ajustez les conditions et enregistrez à nouveau. Les filtres enregistrés du même nom pour le type Vidéo continuent d’apparaître comme listes de lecture intelligentes.</p>` },
    'playlists.manual': { name: 'Listes de lecture manuelles', content: `<p>Les listes de lecture manuelles sont des files de lecture enregistrées que vous créez vous-même. Utilisez <b>Ajouter une nouvelle liste de lecture</b> pour en créer une, puis ajoutez des vidéos depuis les menus contextuels des cartes de médias.</p><p>Une carte de liste de lecture affiche les miniatures de ses premières vidéos. Cliquez sur les miniatures pour démarrer la lecture au premier élément, ou sur le nom de la liste pour modifier la liste, la renommer ou l’exporter. Le lecteur utilise la liste de lecture pour la navigation précédente/suivante.</p>` },
    markers: { name: 'Repères', content: `<p>Les repères sont des moments enregistrés depuis des vidéos. La page Repères les rassemble dans toute la bibliothèque et les affiche sous forme de cartes avec défilement infini.</p><p>Dans le lecteur vous pouvez créer un favori, un signet (y compris des chapitres) ou associer <b>n’importe quelle étiquette de n’importe quelle catégorie</b>. Retrouvez-les depuis cette page ou le panneau des repères du lecteur.</p>` },
    player: { name: 'Lecteur vidéo', content: `<p>Le lecteur intégré prend en charge les commandes de lecture, les listes de lecture, les repères, les miniatures, la modification des métadonnées et les actions de suppression. Il est optimisé pour travailler avec des fichiers vidéo dans le catalogue, pas seulement pour les regarder.</p>` },
    'player.formats': { name: 'Formats pris en charge', content: `<p>Le lecteur utilise le moteur du navigateur pour lire directement les fichiers compatibles tels que MP4 (H.264 + AAC) et WebM (VP8/VP9 + Opus).</p><p>Lorsque <strong>Transcoder les formats non pris en charge</strong> est activé, les formats MKV, AVI, WMV, HEVC et les autres formats incompatibles avec le navigateur sont convertis à la volée via FFmpeg en courts segments pendant le visionnage. La lecture commence généralement en quelques secondes.</p><p><strong>Important :</strong> le transcodage en direct utilise beaucoup de CPU. Si la lecture directe échoue et que le transcodage est activé, l’aperçu au survol d’une carte peut essayer une fois le flux converti. Pour les formats sans aperçu, ouvrez le lecteur intégré.</p><h3>Formats directs recommandés</h3><ul><li>MP4 avec vidéo H.264 et audio AAC.</li><li>WebM avec vidéo VP8/VP9 et audio Opus.</li></ul>` },
    'player.hotkeys': { name: 'Raccourcis du lecteur', content: playerHotkeys.fr },
    'player.marks_playlists': { name: 'Repères et listes de lecture', content: `<p>Le lecteur peut afficher la liste de lecture actuelle et le panneau des repères. Utilisez les repères pour enregistrer les moments importants — favoris, signets/chapitres ou un repère lié à n’importe quelle étiquette — et les listes de lecture pour contrôler l’ordre de lecture.</p><p>L’image actuelle peut être enregistrée comme miniature, et les valeurs de métadonnées peuvent être modifiées sans quitter le lecteur.</p>` },
    sets: { name: 'Paramètres', content: `<p>Les paramètres sont organisés en onglets : Général, Apparence, Bibliothèque, Fichiers, Base de données, Plugins et À propos. Les options du lecteur vidéo et des aperçus se trouvent dans Général. Les scrapers Adult apparaissent dans Plugins lorsque le plugin Adult est activé.</p>` },
    'settings.general': { name: 'Général', content: `<p>Les paramètres généraux contrôlent la langue, l'accès navigateur/LAN, le comportement des filtres, le comptage des vues, le comportement dans la barre système, la protection par mot de passe, le lecteur vidéo intégré, les aperçus sur cartes vidéo et l'IA locale optionnelle. L'adresse du serveur local sur la page d'accueil peut être copiée pour un accès depuis un autre appareil.</p><p>Activez l'accès LAN pour ouvrir le catalogue depuis des téléphones sur le même réseau ; dans un navigateur, vous pouvez aussi installer MediaChips en PWA (Ajouter à l'écran d'accueil).</p>` },
    'settings.general.app': { name: 'App et réseau', content: `<p>Sous <b>Paramètres → Général</b>, vous contrôlez l'accès LAN, l'URL du serveur local pour d'autres appareils et pouvez installer MediaChips en PWA.</p><p>Voir aussi <b>Accès LAN depuis le téléphone</b> et <b>Installer comme appli (PWA)</b>.</p>` },
    'settings.general.lan_phone': { name: 'Accès LAN depuis le téléphone', content: `<p>Activez <b>Autoriser l'accès LAN</b> dans <b>Paramètres → Général</b> pour ouvrir le catalogue depuis des téléphones sur le même réseau. Copiez l'URL du serveur local depuis la page d'accueil ou les paramètres généraux dans le navigateur du téléphone.</p><p>Avec l'accès LAN activé, la page d'accueil affiche des conseils téléphone : installer/ajouter à l'écran d'accueil. Si l'enveloppe installée semble obsolète, forcez l'actualisation (ou effacez les données du site / réinstallez la PWA) sur le téléphone.</p>` },
    'settings.general.pwa_install': { name: 'Installer comme appli (PWA)', content: `<p>Dans un navigateur (pas l'app Electron de bureau), MediaChips peut s'enregistrer comme Progressive Web App. Utilisez <b>Installer l'appli</b> quand le navigateur le propose, ou menu du navigateur → Ajouter à l'écran d'accueil.</p><p>L'installation nécessite généralement HTTPS (ou un proxy inverse). Si le téléphone reste bloqué sur une ancienne enveloppe UI après une mise à jour, forcez l'actualisation ou effacez les données du site / réinstallez la PWA.</p>` },
    'settings.general.locale': { name: 'Langue', content: `<p>Choisissez la langue de l'interface dans <b>Paramètres → Général</b>. Le changement s'applique à toute l'interface et à l'aide intégrée là où des traductions existent.</p>` },
    'settings.general.login': { name: 'Protection par mot de passe', content: `<p>Verrouillage optionnel par mot de passe pour l’application et l’interface navigateur. Une fois activé, l’ouverture de MediaChips exige le mot de passe défini ici.</p>` },
    'settings.general.player': { name: 'Lecteur vidéo', content: `<p>Les options du lecteur intégré se trouvent dans <b>Paramètres → Lecture</b> : lecteur système, fenêtre séparée, restauration de la position, transcodage et contrôles associés.</p><p>Voir aussi <b>Formats pris en charge</b> et <b>Raccourcis du lecteur</b>.</p>` },
    'settings.general.local_ai': { name: 'IA locale', content: `<p>L'IA locale est un assistant optionnel sur l'appareil (Qwen2.5 1.5B, environ 1 Go). Répond dans la langue de l'interface, utilise la documentation intégrée pour les questions pratiques et n'appelle jamais de services IA cloud.</p><h3>Configuration</h3><ol><li>Ouvrez <b>Paramètres → Traitement et maintenance → IA locale</b>.</li><li>Activez <b>Activer l'IA locale</b>.</li><li>Cliquez sur <b>Télécharger le modèle</b> et attendez que le statut soit prêt.</li></ol><p>Le chargement du modèle utilise environ 2–3 Go de RAM.</p><h3>Où l'utiliser</h3><ul><li><b>Chat</b> — menu Aide → IA locale, ou <b>Ouvrir le chat</b> dans les paramètres une fois le modèle prêt.</li><li><b>Filtres</b> — saisissez un objectif et utilisez <b>Aide IA</b>, puis appliquez les lignes suggérées.</li><li><b>Constructeur regex</b> — demandez un motif, puis appliquez ou rejetez la suggestion.</li><li><b>Assistance métadonnées</b> — aide optionnelle là où le panneau IA locale est affiché.</li></ul><p>Si <b>Aide IA</b> est grisée, le modèle n'est pas encore activé ou téléchargé.</p>` },
    'settings.appearance': { name: 'Apparence', content: `<p>Les paramètres d'apparence contrôlent le mode sombre, les couleurs du thème, les cartes, la mise en page (y compris listes de lecture/repères dans la navigation et puces de filtres enregistrés), le basculement <b>aperçu détaillé dans le dialogue d'édition</b>, les pages visibles de pagination et le mode SFW. L'apparence au niveau de la page, comme la taille des cartes et les éléments par page, peut aussi être modifiée depuis le panneau de contrôle sur les pages médias et étiquettes.</p>` },
    'settings.appearance.theme': { name: 'Mode sombre', content: `<p>Choisissez un thème clair, sombre ou système sous <b>Paramètres → Apparence</b>. Système suit la préférence de l'OS.</p>` },
    'settings.appearance.colors': { name: 'Couleurs du thème', content: `<p>Définissez les couleurs d'accent primaires et secondaires de l'interface dans <b>Paramètres → Apparence</b>.</p>` },
    'settings.appearance.cards': { name: 'Cartes', content: `<p>Densité des cartes et champs affichés sur les cartes médias et étiquettes. Valeurs par défaut sous <b>Paramètres → Apparence</b> ; taille des cartes par page aussi disponible depuis le panneau de contrôle.</p>` },
    'settings.appearance.page': { name: 'Mise en page', content: `<p>Options de mise en page sous <b>Paramètres → Apparence</b> :</p><ul><li><b>Ensembles de filtres enregistrés</b> — puces d'application rapide sous le titre de page.</li><li><b>Bouton d'action rapide</b> — bouton flottant avec actions de la barre d'application.</li><li><b>Icônes de champs de métadonnées</b> dans le dialogue d'édition.</li><li><b>Aperçu détaillé dans le dialogue d'édition</b> — si l'aperçu démarre développé.</li><li><b>Champ d'étiquettes combiné</b> — une saisie d'étiquettes au lieu d'un champ par catégorie.</li><li><b>Icônes dans les puces de filtres</b>.</li><li><b>Taille de l'espacement</b> entre éléments (XS–XL).</li><li><b>Pages visibles</b> dans la pagination (5–15).</li></ul>` },
    'settings.appearance.editing_overview': { name: 'Aperçu dans le dialogue d’édition', content: `<p>Contrôle si le panneau d'aperçu dans les dialogues d'édition médias/étiquettes démarre développé. Replié, vous voyez un court résumé et la progression de remplissage ; développez pour voir les stats complètes, dates et chemin du fichier.</p><p>Interrupteur dans <b>Paramètres → Apparence → Mise en page</b>. Le modifier depuis un dialogue d'édition met à jour la préférence globale pour tous les dialogues d'édition.</p>` },
    'settings.appearance.sfw': { name: 'Mode SFW', content: `<p>Le mode SFW masque ou floute les miniatures sensibles pour un visionnage plus sûr en environnement partagé ou public. Sous <b>Paramètres → Général</b>.</p>` },
    'settings.video': { name: 'Vidéo', content: `<p>Les options du lecteur et des aperçus de cartes se trouvent dans <b>Paramètres → Général</b> : lecteur système, fenêtre séparée, restauration de la position de lecture, miniatures statiques, lecture au survol, transcodage en direct et options associées.</p>` },
    'settings.library': { name: 'Bibliothèque', content: `<p>Les paramètres de la bibliothèque définissent la structure du catalogue : champs de métadonnées personnalisés, types de médias, épinglage des champs et étiquettes rapides depuis les chemins.</p>` },
    'media.types': { name: 'Types de médias', content: `<p>Les types de médias regroupent les fichiers par extension et déterminent quels champs de métadonnées sont disponibles sur leurs pages de médias. Vidéo est le principal type pris en charge.</p><p>Ouvrez un type de média pour modifier les champs de métadonnées épinglés et sa visibilité dans la navigation.</p>` },
    'settings.files': { name: 'Fichiers', content: `<p>Les paramètres des fichiers gèrent la modification groupée des chemins et les dossiers surveillés. Le remplissage des fingerprints, la récupération des fichiers manquants et les outils d’aperçus générés se trouvent dans <b>Paramètres → Sources et importation</b>.</p>` },
    'sets.tools.quick_tags': { name: 'Étiquettes rapides', content: `<p>Les étiquettes rapides analysent les mots courants des chemins de fichiers et aident à créer plus rapidement des valeurs d’étiquettes. Elles sont utiles après l’importation d’une bibliothèque aux noms de dossiers ou de fichiers significatifs.</p>` },
    'settings.library.parse_tags': { name: 'Analyser les étiquettes de la bibliothèque', content: `<p>Outils sous <b>Paramètres → Bibliothèque et tags</b> pour analyser les étiquettes à partir des chemins de fichiers et dossiers dans toute la bibliothèque. Utile après import de médias avec des noms de chemin significatifs.</p>` },
    'sets.tools.bulk_paths': { name: 'Modification groupée des chemins', content: `<p>La modification groupée des chemins recherche les enregistrements multimédias par fragment de chemin et prévisualise le remplacement avant son application. Utilisez-la après avoir déplacé un dossier ou modifié un chemin de lecteur.</p>` },
    'settings.files.folder_tags': { name: 'Étiquettes de dossiers', content: `<p>Attribue des étiquettes selon la structure des dossiers lors de l'ajout de médias. Configurez sous <b>Paramètres → Bibliothèque et tags</b>.</p>` },
    'sets.tools.watched_folders': { name: 'Dossiers surveillés', content: `<p>Les dossiers surveillés analysent automatiquement les dossiers configurés et ajoutent les nouveaux fichiers. L’analyse peut être lente sur les grands dossiers ; ne configurez donc que les dossiers que vous souhaitez réellement surveiller.</p><p>Surveillez les changements dans le dossier. Les fichiers nouveaux et perdus seront affichés. Peut fonctionner lentement sur des processeurs faibles et des supports de stockage lents contenant un grand nombre de fichiers.</p><h3>Quelle différence entre les dossiers surveillés et le parcours des dossiers ?</h3><p>Les dossiers surveillés sont vérifiés pour trouver les fichiers nouveaux et perdus. La page Dossiers et les sélecteurs fonctionnent à part : ils n’ouvrent que les emplacements accessibles à MediaChips. Ajouter un dossier surveillé ne change pas ces emplacements.</p><p>Les emplacements accessibles dépendent de votre appareil et de votre configuration. Vous pouvez consulter la liste actuelle sur la page Dossiers et dans les fenêtres de sélection de dossiers.</p><p>Dans Docker, ce sont les dossiers montés sous <code>/media</code> ou indiqués dans <code>MEDIA_CHIPS_MEDIA_ROOTS</code>.</p>` },
    'settings.files.content_hash': { name: 'Fingerprints de déduplication', content: `<p>Voir <b>Base de données → Fingerprints de déduplication</b>. Les fingerprints hybrides ont remplacé les anciens outils distincts de hash de contenu et d’oshash.</p>` },
    'database.fingerprint': { name: 'Fingerprints de déduplication', content: `<p>Le remplissage des fingerprints crée les fingerprints hybrides utilisés pour détecter les doublons : oshash pour les vidéos et les gros fichiers, SHA-256 pour les médias non vidéo plus petits. Les nouveaux fichiers reçoivent généralement leurs fingerprints à l’importation ; exécutez le remplissage pour les anciens médias. Les fingerprints servent aussi à la correspondance de scènes et à la récupération de fichiers déplacés.</p>` },
    'database.video_codec': { name: 'Remplissage des codecs vidéo', content: `<p>Analyse les vidéos pour stocker les métadonnées de codec utilisées par les filtres et le lecteur. Exécutez depuis <b>Paramètres → Bibliothèque et tags</b> pour les anciens médias sans info codec.</p>` },
    'settings.files.find_missing': { name: "Restaurer les chemins des fichiers déplacés", content: `<p>Analyse les dossiers des lecteurs connectés pour trouver les fichiers correspondant à des médias dont les chemins sont rompus dans la base de données. Les correspondances fortes utilisent les hash/fingerprints enregistrés ; les correspondances par taille exigent aussi le même nom de fichier.</p>` },
    'settings.files.generated_previews': { name: 'Aperçus générés', content: `<p>Générez ou effacez les miniatures d’aperçu, grilles et images de repères stockées sur le disque pour les vidéos de la base de données. La génération s’exécute en tâches d’arrière-plan. Les outils de génération et d’effacement des miniatures d’images se trouvent également dans <b>Paramètres → Maintenance</b>.</p>` },
    'settings.files.image_thumbs': { name: 'Miniatures d’images', content: `<p>Génère des miniatures pour les types de médias image. Génération en tâche d'arrière-plan depuis <b>Paramètres → Bibliothèque et tags</b>.</p>` },
    'settings.files.detect_faces': { name: 'Reconnaissance faciale', content: `<p>Point d'entrée sous <b>Paramètres → Bibliothèque et tags</b> pour la détection et la correspondance faciales. Voir l'article complet <b>Reconnaissance faciale</b> pour la configuration et l'usage quotidien.</p>` },
    'settings.files.clear_generated': { name: 'Effacer les images générées', content: `<p>Supprime du disque les aperçus et miniatures générés pour réduire les sauvegardes. Vous pouvez les régénérer plus tard depuis <b>Paramètres → Maintenance</b>.</p>` },
    'settings.database.library_reset': { name: 'Réinitialiser la bibliothèque', content: `<p>Dans <b>Paramètres → Maintenance</b>, Réinitialiser la bibliothèque vide les médias par type (ou tous) et les tags par catégorie (ou tous les tags et catégories). Ce n’est pas la Corbeille : par défaut les éléments y vont, avec suppression définitive optionnelle. La suppression des fichiers ne concerne que les médias. Types de médias, autres champs, attributions restantes et réglages restent.</p>` },
    'sets.tools.video_preview': { name: 'Aperçu vidéo', content: `<p>Les aperçus vidéo comprennent les miniatures statiques, les grilles d’aperçu, les images de timeline au survol depuis le sprite de grille et la lecture au survol. La génération s’exécute en tâches d’arrière-plan et les cartes se mettent à jour lorsque les aperçus sont prêts.</p><p>Lorsque le grand aperçu est activé, faites un clic droit sur l’aperçu agrandi pour définir l’image actuelle comme miniature de la vidéo.</p><p>Effacer les images générées peut réduire la taille de la sauvegarde, mais les aperçus devront être générés de nouveau.</p>` },
    'settings.plugins': { name: 'Plugins', content: `<p>L’onglet Plugins répertorie les plugins installés et fournis, permet de les activer ou de les désactiver, et peut installer des packs depuis un zip ou un dossier. Les versions distribuées en magasin peuvent être livrées sans Adult ; téléchargez le zip Adult depuis mediachips.app et installez-le ici.</p><p>Lorsque le plugin Adult est activé, ses paramètres de scraper apparaissent dans cet onglet.</p>` },
    'settings.plugins.list': { name: 'Plugins installés', content: `<p>Activez ou désactivez les plugins installés et installez des packs depuis un zip ou un dossier sous <b>Paramètres → Plugins</b>.</p>` },
    data_scraper: { name: 'Scraper de données', content: `<p>Les scrapers Adult (informations sur les interprètes et correspondance de scènes) sont fournis par le plugin Adult facultatif sous <b>Paramètres → Bibliothèque et tags</b>. Saisissez une clé API ThePornDB, associez les champs de métadonnées, puis lancez le scraping depuis une étiquette d’interprète ou une vidéo.</p><p><b>Interprètes :</b> créez un champ Catégorie d’étiquettes, épinglez les champs qui doivent recevoir les valeurs du scraper, configurez l’association, ouvrez une étiquette d’interprète et cliquez sur <b>Récupérer les informations</b>.</p><p><b>Scènes :</b> les vidéos nécessitent des fingerprints (oshash). Utilisez Rechercher une scène / scraping automatique depuis une vidéo ou les actions par lot pour faire correspondre une scène par fingerprint ou titre, puis transférez les étiquettes, l’affiche et, éventuellement, les repères du lecteur.</p>` },
    database: { name: 'Base de données', content: `<p>Les paramètres de la base de données gèrent les bases de données locales, les sauvegardes, le dossier de données de l’application et les outils de maintenance : remplissage des fingerprints, remplissage des codecs vidéo, recherche des fichiers manquants et génération ou effacement des images d’aperçu.</p>` },
    'database.open_folder': { name: 'Ouvrir le dossier de données', content: `<p>Ouvre le répertoire de données de l'application contenant les bases de données et fichiers générés. Disponible sous <b>Paramètres → Maintenance</b>.</p>` },
    'database.add': { name: 'Ajouter une base de données', content: `<p>Vous pouvez créer plusieurs bases de données et passer de l’une à l’autre. C’est utile pour séparer des bibliothèques ou tester une nouvelle structure sans modifier le catalogue principal.</p>` },
    'database.backups': { name: 'Gérer les sauvegardes', content: `<p>Les sauvegardes protègent l’état actuel de la base de données. Créez des sauvegardes avant de gros imports, des modifications groupées, des restaurations ou des expérimentations avec la structure des métadonnées.</p>` },
    'database.backups.create': { name: 'Créer des sauvegardes', content: `<p>La création d’une sauvegarde enregistre les données de la base de données et, selon les paramètres, les images générées. Supprimez d’abord les aperçus générés si vous avez besoin d’une archive plus petite.</p>` },
    'database.backups.restore': { name: 'Restaurer des sauvegardes', content: `<p>La restauration remplace la base de données actuelle. Créez d’abord une sauvegarde de l’état actuel si vous pourriez avoir besoin d’y revenir.</p>` },
    'settings.about': { name: 'À propos et inscription', content: `<p>L’onglet À propos contient les informations de l’application et l’état de l’inscription. Lorsque l’application n’est pas inscrite, certaines limites peuvent s’appliquer, comme le nombre d’éléments affichés par page.</p>` },
  },
  ru: {
    app: { name: 'Приложение', content: `<p>MediaChips — локальный каталог медиа. Он хранит базу данных локально, работает через браузерный интерфейс и может отдавать медиа по адресу локального сервера, который показан на главной странице.</p><p>Главные сущности приложения: медиафайлы, пользовательские метаданные, значения тегов, фильтры, плейлисты и встроенный видеоплеер.</p>` },
    'app.first_launch': { name: 'Первый запуск', content: `<p>Хороший порядок первой настройки:</p><ol><li>Короткий диалог <b>Добро пожаловать</b> (один раз на установку).</li><li>В пустой библиотеке укажите <b>папку с файлами</b> — они импортируются, затем папка ставится на отслеживание.</li><li>После импорта используйте <b>Улучшить добавленные</b> для тегов из путей и превью-сеток.</li><li>При желании откройте <b>Настройки → Плагины</b>.</li></ol><p>Каждая новая пустая БД снова предлагает выбрать папку; приветствие не повторяется.</p>` },
    'app.core_concepts': { name: 'Основные понятия', content: `<p><b>Медиа</b> — это файлы в библиотеке. <b>Типы медиа</b> определяют, какие расширения относятся к одной группе.</p><p><b>Пользовательские метаданные</b> задают модель данных. <b>Поле метаданных</b> — это определение, а <b>значение метаданных</b> — заполненное значение у конкретного медиа или тега.</p><p>Поле типа <b>Категория тегов</b> создаёт категорию тегов. Её теги можно назначать медиа и другим тегам.</p>` },
    ui: { name: 'Интерфейс', content: `<p>Интерфейс строится вокруг меню навигации, верхней панели, закреплённой <b>панели управления</b> на страницах элементов, фильтров и вкладок. На компьютере страницы медиа и тегов используют трёхпанельный <b>браузерный макет</b> (сайдбар, сетка, Инспектор). Большинство действий доступны на верхней панели, в панели управления или в контекстном меню элементов.</p>` },
    'ui.menu': { name: 'Меню', content: `<p>Меню навигации сгруппировано в <b>Библиотеку</b> (главная, типы медиа, опционально плейлисты и маркеры), <b>Теги</b> (категории тегов; скрытые — под спойлером) и <b>Систему</b> (настройки).</p><p>Ссылки типов медиа открывают страницы файлов. Ссылки категорий тегов открывают значения тегов из полей типа «Категория тегов». Показ плейлистов и маркеров в меню настраивается в <b>Настройки → Внешний вид</b>.</p>` },
    'ui.useToolbarStore': { name: 'Панель инструментов', content: `<p>Верхняя панель меняется в зависимости от страницы. На страницах медиа и тегов на ней остаются <b>добавление</b>, <b>выделение</b>, <b>вкладки</b> и <b>случайное открытие</b>.</p><p>Сортировка, вид и фильтры для страниц элементов находятся в закреплённой <b>панели управления</b> под верхней панелью. Панель вида меняет размер карточек, отступы, режим отображения и <b>число элементов на странице</b> (25, 50, 75, 99 или ∞ для бесконечной прокрутки).</p>` },
    'ui.control_deck': { name: 'Панель управления элементами', content: `<p>На каждой странице медиа и тегов под верхней панелью есть закреплённая <b>панель управления</b>. На ней показаны заголовок страницы, число элементов, сортировка, группировка, редактирование закреплённых полей, вид и фильтры. Панель остаётся видимой при прокрутке.</p><p>На компьютере сортировка и группировка открываются как полные поля. На телефонах они сворачиваются в кнопки-иконки, чтобы панель умещалась в одну строку. Вид меняет размер карточек, отступы, режим отображения и число элементов на странице. Фильтры раскрываются внутри панели.</p>` },
    'ui.browser_layout': { name: 'Браузерный макет', content: `<p>На компьютере страницы медиа и тегов всегда используют трёхпанельный макет: левый сайдбар (библиотека и теги), центральная сетка и правый <b>Инспектор</b>. Клик по карточке открывает инспектор; двойной клик — редактирование. Переключатель классического макета удалён.</p><p>Сайдбар и инспектор можно свернуть или развернуть кнопками панелей. В сайдбаре тегов доступны поиск, раскрытие/сворачивание категорий и создание тега из поискового запроса.</p>` },
    'ui.edit_dialogs': { name: 'Диалоги редактирования', content: `<p>Диалоги редактирования медиа и тегов используют компактный заголовок и более плотные элементы управления. Левая медиа-панель показывает миниатюру или превью видео с действиями редактирования под ней.</p><p>Блок обзора (информация о файле или теге, даты, путь, заполненность) можно свернуть в одну строку-сводку. Используйте <b>Настройки → Внешний вид → Подробный обзор в диалоге редактирования</b> или переключатель в заголовке обзора. Связанные опции в том же разделе Внешнего вида: иконки мета-полей и объединённый ввод тегов.</p>` },
    'ui.tabs': { name: 'Вкладки', content: `<p>Вкладки позволяют держать важные страницы медиа, тегов и фильтров открытыми. Используйте кнопку вкладки на панели, чтобы сохранить текущее состояние страницы и вернуться к нему позже.</p>` },
    'ui.filters': { name: 'Фильтры', content: `<p>Панель фильтров позволяет комбинировать условия по данным файла, встроенным полям, закрепленным полям метаданных и значениям тегов. Фильтры можно включать, отключать, удалять, сохранять и загружать. Для тегов доступен режим <b>только</b> — исключающее совпадение.</p><p>На страницах медиа поиск дубликатов может временно заменить обычные фильтры и показать похожие файлы (по fingerprint для большинства медиа, по пути для изображений).</p><p>Если включён <b>Локальный ИИ</b>, в расширенных/полных фильтрах кнопка <b>Помощь ИИ</b> превращает короткий запрос на естественном языке в строки фильтров. См. <b>Помощь ИИ для фильтров</b>.</p>` },
    'ui.filters.local_ai': { name: 'Помощь ИИ для фильтров', content: `<p><b>Помощь ИИ</b> превращает короткий запрос в конкретные строки фильтров. Всё выполняется на этом компьютере — без облачных API.</p><h3>Перед началом</h3><ol><li>Откройте <b>Настройки → Обработка медиа → Локальный ИИ</b>.</li><li>Включите Local AI и один раз скачайте модель (~1 ГБ).</li><li>Дождитесь статуса «скачано» или «загружено».</li></ol><p>Пока модель не готова, кнопка <b>Помощь ИИ</b> остаётся неактивной.</p><h3>В панели фильтров</h3><ol><li>Откройте фильтры в режиме <b>Полные</b>.</li><li>Введите цель, например <code>рейтинг &gt; 4</code>, <code>избранное</code>, <code>не смотрел месяц</code>, <code>1080p</code> или <code>Tags: имя</code>.</li><li>Нажмите <b>Помощь ИИ</b>, проверьте предложенные фильтры и нажмите <b>Применить</b>.</li><li>Затем нажмите основную кнопку <b>Применить</b> на панели фильтров, чтобы применить их к библиотеке.</li></ol><p>Закреплённые мета-поля работают по имени (<code>Girls: Lara</code>). Имена тегов при применении превращаются в ID. Неизвестные поля и теги пропускаются. Подробности настройки — в разделе <b>Настройки → Локальный ИИ</b>.</p>` },
    'ui.selection': { name: 'Режим выделения', content: `<p>Режим выделения нужен для массовых действий. Выберите несколько медиафайлов или тегов, затем используйте действия верхней панели для редактирования значений метаданных, организации по тегу и других операций.</p>` },
    media: { name: 'Медиатека', content: `<p>Страницы медиа показывают файлы выбранного типа. Доступны пагинация или бесконечная прокрутка (∞ в числе элементов на странице), фильтры, сортировка, настройка карточек, drag-and-drop добавление и быстрые действия.</p>` },
    'media.adding': { name: 'Добавление медиа', content: `<p>Добавляйте медиа с верхней панели на странице медиа. В Electron можно выбирать папки напрямую, в браузере можно вставлять пути.</p><p>Диалог добавления поддерживает проверку дубликатов, исключаемые пути и парсинг тегов из путей. Добавление запускает фоновую задачу, видимую в списке задач.</p><p>После импорта в диалоге результата может появиться блок <b>Улучшить добавленные</b>. Основное действие <b>Улучшить сейчас</b> безопасно добавляет теги из путей, 3×3 превью-сетки (~9× точнее поиск сцен, чем один thumb) и индекс визуального поиска (CLIP) — без перемещения файлов. В <b>Дополнительно</b> — лица, главы, теги от соседей, раскладка по тегам, скрапинг или <b>Сделать всё возможное</b>. У каждого пункта есть иконка справки.</p>` },
    'media.adding.neighbor_tags': { name: 'Теги от похожих файлов', content: `<p>Предлагает теги от визуально похожих элементов уже в библиотеке (соседи по visual hash / fingerprint).</p><p>Уверенные совпадения могут примениться сразу; более слабые остаются на проверку в диалоге результата. Лучше работает, когда у похожих видео уже хорошие теги.</p>` },
    'media.adding.blind_faces': { name: 'Теги для неизвестных лиц', content: `<p>После поиска лиц группы похожих неразмеченных лиц могут стать новыми тегами Person (<code>Person 1</code>, <code>Person 2</code>, …) и назначиться видео.</p><p>Нужна категория людей в <b>Настройки → Обслуживание → Распознавание лиц</b>. Позже переименуйте теги на странице тега; добавьте фото, если хотите, чтобы в будущем лица матчились с ними.</p>` },
    'media.adding.chapters': { name: 'Автоглавы', content: `<p>Находит склейки сцен (и связанные признаки вроде тишины/титров, когда доступны) через ffmpeg и сохраняет их как главы на таймлайне.</p><p>Существующие автоглавы пропускаются, пока не выберете пересоздание. Ручные закладки и теговые метки не удаляются. Позже то же можно запустить в <b>Настройки → Обработка медиа</b>.</p>` },
    'media.adding.organize': { name: 'Раскладка по папкам тегов', content: `<p>Перемещает только что добавленные файлы в папки под выбранным корнем по вашей последней структуре <b>Организовать по тегу</b> (порядок категорий и именование).</p><p>Внимательно проверьте корень — файлы двигаются на диске, пути в базе обновляются. Позже то же можно сделать для любого выделения с верхней панели в режиме выбора.</p>` },
    'media.parser': { name: 'Парсер тегов по пути', content: `<p>Когда парсинг тегов включён, приложение делит имена папок и файлов по пробелам, запятым, подчёркиваниям, дефисам, точкам и скобкам, затем сравнивает фразы с именами тегов и синонимами.</p><p>Если найдено совпадение, тег назначается медиафайлу. Более длинные имена тегов имеют приоритет над короткими префиксами в той же категории.</p><p>Опциональный локальный нейропарсер используется только для предложения новых тегов по путям, а не для автоматического назначения существующих тегов.</p><p>Параметры парсера настраиваются в настройках поля метаданных, которое используется как категория тегов.</p><p>В диалоге результата импорта пункт <b>Автотеги из путей</b> запускает тот же парсер для только что добавленных файлов.</p>` },
    'media.adding.visual_search': { name: 'Индекс визуального поиска', content: `<p>Строит локальный CLIP-индекс эмбеддингов для видео, чтобы работать <b>Find scene</b>, семантически похожий поиск и связанные визуальные инструменты.</p><p>В диалоге результата импорта включите <b>Подготовить поиск сцен по описанию</b> в блоке «Улучшить». Модель CLIP скачивается один раз (~150 МБ) после подтверждения и остаётся на этом компьютере.</p><p>Индекс также можно достроить позже в <b>Настройки → Обслуживание → Поиск по смыслу</b>. Индексация не создаёт теги по кадрам.</p>` },
    'media.face_recognition': { name: 'Распознавание лиц', content: `<p>Распознавание лиц находит лица в видео и может автоматически ставить теги людей. Всё работает локально. Модель детекции SCRFD (~16 МБ) и модель распознавания InsightFace R50 (~170 МБ) скачиваются один раз из настроек или при первом поиске/запоминании/сопоставлении, только после подтверждения скачивания.</p><h3>Первичная настройка</h3><ol><li>Откройте <b>Настройки → Обслуживание → Распознавание лиц</b>.</li><li>Выберите <b>категорию людей</b> — любую категорию тегов, где есть люди и фото лиц. У каждого, кого нужно узнавать, должно быть фото на странице тега (_main или _avatar).</li><li>Нажмите <b>Запомнить лица по фото</b>, чтобы приложение выучило этих людей.</li><li>Нажмите <b>Найти лица в видео</b>. При настройках по умолчанию сопоставление идёт сразу после поиска и ставит теги.</li></ol><h3>Обычная работа</h3><p>После настройки полный мастер каждый раз не нужен:</p><ul><li>ПКМ по видео → <b>Найти лица</b></li><li>ПКМ → <b>Посмотреть лица</b> — кропы и совпадения (подтвердить, назначить или сбросить)</li><li>Или опция в диалоге результата импорта</li><li>Или повторный прогон библиотеки в Настройках</li></ul><p>Когда добавляете новых людей с фото, снова запустите <b>Запомнить лица по фото</b> (или пересоберите библиотеку лиц), затем поиск/сопоставление.</p><h3>Подсказки</h3><ul><li>Для простого сценария оставьте включёнными <b>Сопоставлять сразу после поиска лиц</b> и <b>Автоматически ставить теги</b>.</li><li>Если появляются ложные совпадения — поднимите порог в «Дополнительно» или включите <b>Только предлагать</b>.</li><li>Шаг 5 (ручной матч) нужен только если автосопоставление выключено или хотите перематчить уже найденные кропы.</li></ul>` },
    'media.view': { name: 'Вид и сортировка', content: `<p>Сортировка упорядочивает медиа по имени, пути, дате, рейтингу, встроенным полям или закрепленным полям метаданных. Сортировка, группировка, вид и фильтры находятся в закреплённой <b>панели управления</b> под верхней панелью; на телефонах сортировка и группировка сворачиваются в иконки.</p><p>Панель вида управляет размером карточек, отступами, режимом отображения и числом элементов на странице. Для видео доступны карточки, строки, широкий вид и masonry.</p>` },
    'media.file_paths': { name: 'Пути файлов', content: `<p>Каждый медиафайл хранит путь, расширение, имя файла и данные превью. Если файлы перемещены на диске, используйте инструменты редактирования путей вместо повторного импорта.</p><p>Массовое редактирование путей может найти часть пути и заменить её сразу во многих записях.</p>` },
    tags: { name: 'Теги', content: `<p>Теги — это значения внутри полей метаданных типа «Категория тегов». Их можно назначать медиафайлам и другим тегам, создавая связи вроде исполнитель → страна или фильм → актёр.</p>` },
    'tags.categories': { name: 'Категории тегов', content: `<p>Категория тегов создаётся полем метаданных типа «Категория тегов». Настройки категории определяют видимость в меню, встроенные поля вроде рейтинга или избранного и дочерние поля на страницах тегов.</p><p>Отдельная опция «Метки в плеере» больше не нужна — для меток плеера можно выбрать любой тег из любой категории.</p>` },
    'tags.tag_page': { name: 'Страница тега', content: `<p>Страница тега показывает одно значение тега и связанные с ним медиа. Если закреплены дочерние поля, тег может иметь изображения, цвет, рейтинг, заметки и другие значения.</p>` },
    'tags.session_focus': { name: 'Лоток тегов', content: `<p><b>Лоток тегов</b> (фокус сессии) хранит набор тегов на текущую сессию браузера, чтобы быстрее размечать медиа, не ища одни и те же теги снова и снова. Пока в лотке есть теги, внизу сетки медиа/тегов/папок показывается панель. На странице папок она объединяется с буфером выбора файлов в один док.</p><h3>Как добавить в лоток</h3><ul><li>ПКМ по карточке тега → <b>В фокус сессии</b></li><li>На странице тега — действие в панели</li><li>ПКМ по чипу закреплённого тега на карточке медиа → <b>В фокус сессии</b></li><li>Перетащите карточку или чип тега на панель</li></ul><p>Один чип снимается крестиком, весь лоток — кнопкой очистки.</p><h3>Панель</h3><ul><li>Лишние чипы сворачиваются в +N</li><li>Клик по чипу открывает страницу тега; перетаскивание на карточку медиа добавляет тег (на карточку тега — вложенный тег)</li><li><b>Есть все</b> — медиа, у которых есть каждый тег лотка</li><li><b>Нет ни одного</b> — медиа без тегов лотка</li><li>Применить все добавляет все теги лотка к выделенным или сфокусированным карточкам</li></ul><h3>Шорткаты</h3><p><kbd>T</kbd> применяет весь лоток к фокусу или выделению. <kbd>Shift+T</kbd> снимает эти теги. В режиме ревью (Q–O) эти клавиши не перехватываются. Если лоток пуст, T по-прежнему фокусирует поиск тегов в сайдбаре.</p><p>Лоток хранится только на сессию.</p>` },
    meta: { name: 'Пользовательские метаданные', content: `<p>Пользовательские метаданные — это модель данных приложения. Создавайте поля для информации, которую хотите хранить: текст, числа, даты, рейтинги, чекбоксы или выбираемые значения тегов.</p><p>Поля — это определения. Значения заполняются позже на карточках медиа, в диалогах редактирования или на страницах тегов.</p>` },
    'meta.assign': { name: 'Закрепление полей', content: `<p>Закрепление (прикрепление) полей метаданных определяет, где определение поля становится доступным для заполнения значений.</p><p>Основной экран для закрепления — <b>Настройки → Библиотека и теги → Поля медиа и тегов</b>. Переключайтесь между <b>Типами медиа</b> и <b>Категориями тегов</b>, выберите элемент в списке и перетаскивайте поля для закрепления или открепления.</p><h3>Закрепление к типам медиа</h3><p>Прикрепите поле к одному или нескольким типам медиа, например к Видео. После закрепления поле появится на карточках медиа, в диалоге редактирования медиа, в фильтрах и сортировке.</p><p>Настроить это можно в диалоге редактирования поля метаданных в разделе <b>Закреплено</b> или в <b>Настройки → Библиотека и теги → Типы медиа</b> при редактировании типа.</p><h3>Закрепление к категориям тегов</h3><p>Только поля типа <b>Категория тегов</b> могут иметь дочерние поля, закреплённые к их категории. Дочернее поле, например Страна или День рождения, закреплённое к категории Исполнители, появится на странице каждого тега-исполнителя и в диалоге редактирования тега.</p><p>Откройте поле типа «Категория тегов» для редактирования и используйте вкладку <b>Дочерние поля</b> в разделе <b>Закреплено</b> или экран <b>Настройки → Библиотека и теги → Поля медиа и тегов</b> с переключателем <b>Категории тегов</b>.</p><p><b>Важно:</b> снятие закрепления с типа медиа или категории тегов также удаляет все сохранённые значения этого поля у затронутых медиафайлов или тегов.</p>` },
    meta_types: { name: 'Типы полей', content: `<p>Тип поля определяет, как значения редактируются, отображаются, фильтруются и сортируются. Выбирайте самый простой тип, который подходит данным.</p>` },
    'meta_types.tags': { name: 'Категория тегов', content: `<p>Здесь вы создаёте и настраиваете категорию тегов. В меню навигации появится страница этой категории — на ней вы добавляете сами теги. Подходит для жанров, людей, стран, студий, цветов и любых повторно используемых классификаций.</p><p>Теги этой категории можно привязывать к меткам плеера без специальной опции marks.</p>` },
    'meta_types.string': { name: 'Текст', content: `<p>Текстовые поля хранят описания, заметки и произвольные значения. Редактор начинается с одной строки и растёт вместе с текстом (как у закладок). Используйте их, когда значение не нужно переиспользовать как тег.</p>` },
    'meta_types.number': { name: 'Число', content: `<p>Числовые поля хранят счетчики, размеры, баллы и другие числа. Их можно использовать в фильтрах и сортировке.</p>` },
    'meta_types.boolean': { name: 'Чекбокс', content: `<p>Чекбоксы хранят значения да/нет. Используйте их для флагов, не связанных с избранным или закладками.</p>` },
    'meta_types.rating': { name: 'Рейтинг', content: `<p>Рейтинг — числовое поле, отображаемое звёздами или другой иконкой. В настройках поля можно менять максимум, цвет, иконку и половинные шаги.</p>` },
    'meta_types.date': { name: 'Дата', content: `<p>Поля даты подходят для даты релиза, дня рождения, последнего просмотра или архивирования. Они хорошо работают с фильтрами по датам.</p>` },
    playlists: { name: 'Плейлисты', content: `<p>На странице плейлистов в MediaChips есть два типа:</p><ul><li><b>Умные плейлисты</b> следуют сохранённым правилам фильтрации и обновляются автоматически при изменении библиотеки.</li><li><b>Мои плейлисты</b> хранят фиксированный список видео в заданном порядке, который вы собираете вручную.</li></ul>` },
    'playlists.smart': { name: 'Умные плейлисты', content: `<p>Умные плейлисты — это динамические очереди воспроизведения на основе сохранённых фильтров. Это не фиксированный список: в плейлист попадают все видео, подходящие под условия, а количество обновляется при добавлении, редактировании или удалении медиа.</p><h3>Как создать умный плейлист</h3><ol><li>Откройте страницу медиа типа <b>Видео</b>.</li><li>Откройте панель фильтров и задайте нужные условия: теги, рейтинг, избранное, данные файла, закреплённые поля метаданных и другие.</li><li>Примените фильтры и убедитесь, что результат верный.</li><li>Нажмите <b>Сохранить</b> в панели фильтров, введите имя и подтвердите.</li><li>Сохранённый фильтр появится на странице плейлистов в разделе <b>Умные плейлисты</b>.</li></ol><h3>Воспроизведение</h3><p>Нажмите на карточку умного плейлиста или кнопку воспроизведения в строке списка. Воспроизведение начнётся с первого подходящего видео, затем в плеер загрузится полная отфильтрованная очередь. Для перехода между видео используйте панель плейлиста в плеере.</p><h3>Изменение условий</h3><p>Чтобы изменить состав видео, откройте страницу видео, загрузите сохранённый фильтр из чипов над списком, измените условия и сохраните снова. Сохранённые фильтры с именем для типа Видео продолжают отображаться как умные плейлисты.</p>` },
    'playlists.manual': { name: 'Ручные плейлисты', content: `<p>Ручные плейлисты — это сохранённые очереди воспроизведения, которые вы собираете сами. Нажмите <b>Добавить плейлист</b>, чтобы создать новый, затем добавляйте видео через контекстное меню на карточках медиа.</p><p>Карточка плейлиста показывает превью первых видео. Нажмите на превью, чтобы начать воспроизведение с первого элемента, или на название, чтобы редактировать список, переименовать или экспортировать плейлист. Плеер использует плейлист для перехода к предыдущему и следующему видео.</p>` },
    markers: { name: 'Маркеры', content: `<p>Маркеры — это сохранённые моменты видео. Страница маркеров собирает их по всей библиотеке и показывает карточками с бесконечной прокруткой.</p><p>В плеере можно создать избранное, закладку (включая главы) или привязать <b>любой тег из любой категории</b>. Затем возвращайтесь к ним с этой страницы или из панели меток плеера.</p>` },
    'markers.suggested_moments': { name: 'Поиск похожих моментов', content: `<p>Отметьте несколько примеров нужным тегом. Затем откройте страницу тега и нажмите <b>Найти похожие моменты</b>. Поиск найдёт визуально похожие сцены в библиотеке, чтобы не приходилось вручную перематывать каждое видео. Для поиска нужны модель CLIP и индекс видеопревью.</p><p>Нажмите на миниатюру, чтобы рассмотреть кадр, или на таймкод, чтобы посмотреть сцену. Часы с галочкой обозначают кадр на точном таймкоде. Значок картинки обозначает обложку видео, время кадра которой может отличаться.</p><p>Подтвердите подходящую сцену, чтобы создать маркер с тем же тегом. Подтверждённые маркеры могут стать примерами для следующих поисков. Отклоните неподходящую сцену, чтобы убрать её из списка и понизить похожие кадры в будущей выдаче.</p>` },
    player: { name: 'Видеоплеер', content: `<p>Встроенный плеер поддерживает управление воспроизведением, плейлисты, метки, превью, редактирование метаданных и действия удаления. Он предназначен не только для просмотра, но и для работы с видео внутри каталога.</p>` },
    'player.formats': { name: 'Поддерживаемые форматы', content: `<p>Плеер использует движок браузера для прямого воспроизведения совместимых файлов: MP4 (H.264 + AAC), WebM (VP8/VP9 + Opus).</p><p>Плеер сначала пробует оригинал, включая HEVC и MKV, если их поддерживают браузер и ОС. При включённом <strong>Транскодировать неподдерживаемые форматы</strong> ошибка декодирования или неподдерживаемая аудиодорожка позволяют перейти на потоковую конвертацию FFmpeg. Выключение этой настройки не запрещает просмотр оригинала. Потоковое транскодирование не сохраняет полную копию видео; старые файлы дискового кэша удаляются автоматически до заданного лимита (по умолчанию 5 ГБ на библиотеку).</p><p><strong>Важно:</strong> потоковое транскодирование создаёт высокую нагрузку на CPU. Если прямое воспроизведение не удалось и транскодирование включено, превью при наведении на карточку может один раз попробовать конвертированный поток. Для форматов без превью откройте встроенный плеер.</p><h3>Рекомендуемые форматы для прямого воспроизведения</h3><ul><li>MP4 с видео H.264 и аудио AAC.</li><li>WebM с видео VP8/VP9 и аудио Opus.</li></ul>` },
    'player.hotkeys': { name: 'Горячие клавиши плеера', content: playerHotkeys.ru },
    'player.marks_playlists': { name: 'Метки и плейлисты', content: `<p>Плеер может показывать текущий плейлист и панель меток. Метки сохраняют важные моменты — избранное, закладки/главы или метку с любым тегом — а плейлисты управляют порядком воспроизведения.</p><p>Текущий кадр можно сохранить как превью, а значения метаданных можно редактировать прямо из плеера.</p>` },
    sets: { name: 'Настройки', content: `<p>Настройки разделены на вкладки: Общие, Внешний вид, Библиотека, Файлы, База данных, Плагины и О приложении. Плеер и превью видео находятся во вкладке Общие. Adult-скраперы появляются во вкладке Плагины, когда включён плагин Adult.</p>` },
    'settings.general': { name: 'Общие', content: `<p>Общие настройки управляют языком, доступом из браузера/LAN, поведением фильтров, счётчиком просмотров, треем, защитой паролем, встроенным видеоплеером, превью на карточках и опциональным локальным ИИ. Адрес локального сервера на главной странице можно скопировать для доступа с другого устройства.</p><p>Включите доступ по LAN, чтобы открывать каталог с телефонов в той же сети; в браузере MediaChips также можно установить как PWA (Добавить на домашний экран).</p>` },
    'settings.general.app': { name: 'Приложение и сеть', content: `<p>В <b>Настройки → Основные</b> управляются доступ по LAN, URL локального сервера для других устройств и установка MediaChips как PWA.</p><p>См. также <b>Доступ с телефона по LAN</b> и <b>Установка как приложение (PWA)</b>.</p>` },
    'settings.general.lan_phone': { name: 'Доступ с телефона по LAN', content: `<p>Включите <b>Разрешить доступ по LAN</b> в <b>Настройки → Основные</b>, чтобы открывать каталог с телефонов в той же сети. Скопируйте URL локального сервера с главной страницы или из общих настроек в браузер телефона.</p><p>При включённом LAN на главной странице появляются подсказки для телефона: установка / добавление на домашний экран. Если установленная оболочка выглядит устаревшей, сделайте принудительное обновление страницы (или очистите данные сайта / переустановите PWA) на телефоне.</p>` },
    'settings.general.pwa_install': { name: 'Установка как приложение (PWA)', content: `<p>В браузере (не в десктопном приложении Electron) MediaChips может регистрироваться как Progressive Web App. Используйте <b>Установить приложение</b>, когда браузер предлагает это, или меню браузера → Добавить на домашний экран.</p><p>Обычно для установки нужен HTTPS (или reverse proxy). Если после обновления телефон залип на старой оболочке UI, сделайте принудительное обновление страницы или очистите данные сайта / переустановите PWA.</p>` },
    'settings.general.locale': { name: 'Язык', content: `<p>Язык интерфейса выбирается в <b>Настройки → Основные</b>. Изменение применяется ко всему интерфейсу и встроенной справке, где есть перевод.</p>` },
    'settings.general.login': { name: 'Защита паролем', content: `<p>Опциональная блокировка паролем для приложения и браузерного интерфейса. При включении для открытия MediaChips потребуется заданный здесь пароль.</p>` },
    'settings.general.player': { name: 'Видеоплеер', content: `<p>Параметры встроенного плеера находятся в <b>Настройки → Просмотр</b>: системный плеер, отдельное окно, восстановление позиции, транскодирование и связанные опции.</p><p>См. также <b>Поддерживаемые форматы</b> и <b>Горячие клавиши плеера</b>.</p>` },
    'settings.general.local_ai': { name: 'Локальный ИИ', content: `<p>Локальный ИИ — опциональный помощник на этом компьютере (Qwen2.5 1.5B, около 1 ГБ). Отвечает на языке интерфейса, для вопросов «как сделать…» опирается на встроенную документацию и не вызывает облачные ИИ-сервисы.</p><h3>Настройка</h3><ol><li>Откройте <b>Настройки → Обработка медиа → Локальный ИИ</b>.</li><li>Включите <b>Включить Local AI</b>.</li><li>Нажмите <b>Скачать модель</b> и дождитесь готовности.</li></ol><p>Загрузка модели занимает примерно 2–3 ГБ RAM.</p><h3>Где пользоваться</h3><ul><li><b>Чат</b> — меню Справка → Локальный ИИ или кнопка <b>Открыть чат</b> в настройках после скачивания модели.</li><li><b>Фильтры</b> — опишите цель и нажмите <b>Помощь ИИ</b>, затем примените предложенные строки.</li><li><b>Regex Builder</b> — запросите pattern и примените или отклоните подсказку.</li><li><b>Метаданные</b> — там, где показана панель Local AI.</li></ul><p>Если <b>Помощь ИИ</b> серая — модель ещё не включена или не скачана.</p>` },
    'settings.appearance': { name: 'Внешний вид', content: `<p>Настройки внешнего вида управляют тёмным режимом, цветами темы, карточками, макетом страниц (включая показ плейлистов/маркеров в навигации и чипы сохранённых фильтров), переключателем <b>подробного обзора в диалоге редактирования</b>, числом видимых страниц пагинации и SFW-режимом. Вид конкретной страницы, включая число элементов, также можно менять с панели управления на страницах медиа и тегов.</p>` },
    'settings.appearance.theme': { name: 'Тёмный режим', content: `<p>Выберите светлую, тёмную тему или следование системе в <b>Настройки → Внешний вид</b>. Режим «Система» использует настройку ОС.</p>` },
    'settings.appearance.colors': { name: 'Цвета темы', content: `<p>Задайте основной и дополнительный акцентные цвета интерфейса в <b>Настройки → Внешний вид</b>.</p>` },
    'settings.appearance.cards': { name: 'Карточки', content: `<p>Плотность карточек и какие поля показываются на карточках медиа и тегов. Значения по умолчанию — в <b>Настройки → Внешний вид</b>; размер карточек на странице также меняется с панели управления.</p>` },
    'settings.appearance.page': { name: 'Макет страницы', content: `<p>Параметры макета страницы в <b>Настройки → Внешний вид</b>:</p><ul><li><b>Сохранённые наборы фильтров</b> — чипы быстрого применения под заголовком страницы.</li><li><b>Кнопка быстрых действий</b> — плавающая кнопка с действиями верхней панели.</li><li><b>Иконки мета-полей</b> в диалоге редактирования.</li><li><b>Подробный обзор в диалоге редактирования</b> — раскрывать ли обзор при открытии.</li><li><b>Объединённое поле тегов</b> — один ввод вместо отдельного поля на категорию.</li><li><b>Иконки в чипах фильтров</b>.</li><li><b>Размер отступов</b> между элементами (XS–XL).</li><li><b>Число видимых страниц</b> в пагинации (5–15).</li></ul>` },
    'settings.appearance.editing_overview': { name: 'Обзор в диалоге редактирования', content: `<p>Определяет, раскрыта ли панель обзора в диалогах редактирования медиа/тегов при открытии. В свёрнутом виде видна краткая сводка и прогресс заполнения; разверните, чтобы увидеть полную статистику, даты и путь к файлу.</p><p>Переключатель находится в <b>Настройки → Внешний вид → Макет страницы</b>. Изменение из любого диалога редактирования обновляет глобальную настройку для всех диалогов редактирования.</p>` },
    'settings.appearance.sfw': { name: 'Режим SFW', content: `<p>Режим SFW скрывает или размывает чувствительные миниатюры для более безопасного просмотра в общих или публичных местах. Настройка в <b>Настройки → Основные</b>.</p>` },
    'settings.video': { name: 'Видео', content: `<p>Параметры плеера и превью на карточках находятся в <b>Настройки → Общие</b>: системный плеер, отдельное окно, восстановление позиции, статичные миниатюры, воспроизведение при наведении, транскодирование и связанные опции.</p>` },
    'settings.library': { name: 'Библиотека', content: `<p>Настройки библиотеки задают структуру каталога: поля метаданных, типы медиа, закрепление полей и быстрые теги из путей.</p>` },
    'media.types': { name: 'Типы медиа', content: `<p>Типы медиа группируют файлы по расширениям и определяют, какие поля метаданных доступны на страницах этих файлов. Основной поддерживаемый тип — Видео.</p><p>Откройте тип медиа, чтобы изменить закреплённые поля и видимость в навигации.</p>` },
    'settings.files': { name: 'Файлы', content: `<p>Настройки файлов управляют массовым редактированием путей и отслеживаемыми папками. Заполнение fingerprint, поиск потерянных файлов и работа с превью находятся в <b>Настройки → Источники и импорт</b>.</p>` },
    'sets.tools.quick_tags': { name: 'Быстрые теги', content: `<p>Быстрые теги анализируют популярные слова из путей файлов и помогают быстрее создавать значения тегов. Это полезно после импорта библиотеки с осмысленными именами папок и файлов.</p>` },
    'settings.library.parse_tags': { name: 'Парсинг тегов библиотеки', content: `<p>Инструменты в <b>Настройки → Библиотека и теги</b> для парсинга тегов из путей файлов и папок по всей библиотеке. Полезно после импорта медиа с осмысленными именами путей.</p>` },
    'sets.tools.bulk_paths': { name: 'Массовое редактирование путей', content: `<p>Массовое редактирование путей ищет записи по фрагменту пути и показывает замену перед применением. Используйте его после переноса папки или изменения диска.</p>` },
    'settings.files.folder_tags': { name: 'Теги по папкам', content: `<p>Назначение тегов по структуре папок при добавлении медиа. Настраивается в <b>Настройки → Библиотека и теги</b>.</p>` },
    'sets.tools.watched_folders': { name: 'Отслеживаемые папки', content: `<p>Отслеживаемые папки автоматически сканируют выбранные директории и добавляют новые файлы. На больших папках сканирование может быть медленным, поэтому выбирайте только нужные папки.</p><p>Отслеживать изменения в папке. Новые и потерянные файлы будут показаны. Может работать медленно на слабых процессорах и медленных носителях при большом количестве файлов.</p><h3>Чем отслеживаемые папки отличаются от обзора папок?</h3><p>В отслеживаемых папках приложение ищет новые и потерянные файлы. Страница «Папки» и окна выбора папки работают отдельно: они открывают только места, доступные MediaChips. Добавление отслеживаемой папки этот список не меняет.</p><p>Список мест, доступных для обзора, зависит от устройства и настроек. Актуальный список можно посмотреть на странице «Папки» и в окнах выбора папки.</p><p>В Docker это папки, подключённые в <code>/media</code> или перечисленные в <code>MEDIA_CHIPS_MEDIA_ROOTS</code>.</p>` },
    'settings.files.content_hash': { name: 'Fingerprint для дедупа', content: `<p>См. <b>База данных → Fingerprint для дедупа</b>. Для всех медиа используется OpenSubtitles oshash.</p>` },
    'database.fingerprint': { name: 'Fingerprint для дедупа', content: `<p>Заполнение fingerprint записывает OpenSubtitles oshash для поиска дубликатов. Oshash быстрый: читаются только небольшие куски в начале и конце файла. У новых файлов fingerprint обычно появляется при импорте; для старых запустите заполнение. Также используется для сопоставления сцен и восстановления перемещённых файлов.</p>` },
    'database.video_codec': { name: 'Заполнение кодеков видео', content: `<p>Сканирует видео и сохраняет метаданные кодека для фильтров и решений плеера. Запускайте из <b>Настройки → Обслуживание</b> для старых медиа без сведений о кодеке.</p>` },
    'settings.files.find_missing': { name: "Восстановление путей перемещённых файлов", content: `<p>Сканирует папки на подключённых дисках и ищет файлы, соответствующие медиа с битым путём в базе. Точные совпадения — по oshash; по размеру — только если совпадает имя файла.</p>` },
    'settings.files.generated_previews': { name: 'Сгенерированные превью', content: `<p>Создание и очистка превью, сеток и изображений меток на диске для видео из базы. Генерация выполняется фоновыми задачами. Генерация превью изображений и очистка также находятся в <b>Настройки → Обслуживание</b>.</p><p>Для видео лучше 3×3 <b>сетки</b> (contact sheet), а не один thumb: CLIP индексирует каждый тайл и даёт примерно в 9 раз больше сэмплов сцен для «Найти сцену», семантически похожих и similar radio.</p>` },
    'settings.files.image_thumbs': { name: 'Миниатюры изображений', content: `<p>Генерация миниатюр для типов медиа-изображений. Выполняется фоновой задачей из <b>Настройки → Обслуживание</b>.</p>` },
    'settings.files.detect_faces': { name: 'Распознавание лиц', content: `<p>Точка входа в <b>Настройки → Обслуживание</b> для поиска и сопоставления лиц. Полное описание — в статье <b>Распознавание лиц</b>.</p>` },
    'settings.files.clear_generated': { name: 'Очистка сгенерированных изображений', content: `<p>Удаляет сгенерированные превью и миниатюры с диска, чтобы уменьшить размер резервных копий. Позже их можно создать заново в <b>Настройки → Обслуживание</b>.</p>` },
    'settings.database.library_reset': { name: 'Очистка библиотеки', content: `<p>В <b>Настройки → Обслуживание</b> очистка библиотеки удаляет медиа по типу (или все типы) и теги по категории (или все теги и категории). Это не Корзина: по умолчанию элементы туда попадают, с опцией удаления навсегда. Удаление файлов с диска только для медиа. Типы медиа, остальные поля, оставшиеся назначения и настройки базы сохраняются.</p>` },
    'sets.tools.video_preview': { name: 'Превью видео', content: `<p>Превью видео включают статичные миниатюры, сетки кадров, кадры таймлайна и воспроизведение при наведении. Генерация идёт фоновыми задачами, карточки обновляются по готовности.</p><p>При включённом большом превью щёлкните по нему правой кнопкой, чтобы установить текущий кадр как превью видео.</p><p>Очистка сгенерированных изображений уменьшает размер резервной копии, но превью придётся создавать заново.</p>` },
    'settings.plugins': { name: 'Плагины', content: `<p>Вкладка Плагины показывает установленные и встроенные плагины, позволяет включать и отключать их, а также устанавливать пакеты из zip или папки. Сборки из магазина могут поставляться без Adult — скачайте zip с mediachips.app и установите здесь.</p><p>Когда плагин Adult включён, настройки скрапера появляются на этой вкладке.</p>` },
    'settings.plugins.list': { name: 'Установленные плагины', content: `<p>Включение и отключение установленных плагинов, а также установка пакетов из zip или папки в <b>Настройки → Плагины</b>.</p>` },
    data_scraper: { name: 'Скрапер данных', content: `<p>Adult-скраперы (информация об исполнителях и поиск сцен) входят в опциональный плагин Adult в <b>Настройки → Библиотека и теги</b>. Укажите API-ключ ThePornDB, настройте соответствие полей, затем запускайте скрапинг с тега исполнителя или видео.</p><p><b>Исполнители:</b> создайте поле типа «Категория тегов», закрепите поля для значений скрапера, настройте соответствие, откройте тег и нажмите <b>Спарсить информацию</b>.</p><p><b>Сцены:</b> у видео должны быть fingerprint (oshash). Используйте поиск сцены / авто-скрап для видео или пакетные действия, чтобы найти совпадение по fingerprint или названию, затем перенесите теги, постер и опционально маркеры плеера.</p>` },
    database: { name: 'База данных', content: `<p>Настройки базы данных управляют локальными базами, резервными копиями, папкой данных приложения и обслуживанием: заполнение fingerprint, кодеков видео, поиск потерянных файлов, создание и очистка превью.</p>` },
    'database.open_folder': { name: 'Открыть папку данных', content: `<p>Открывает каталог данных приложения с базами данных и сгенерированными файлами. Доступно в <b>Настройки → Обслуживание</b>.</p>` },
    'database.add': { name: 'Добавление базы данных', content: `<p>Можно создать несколько баз данных и переключаться между ними. Это удобно для разных библиотек или проверки новой структуры без изменения основного каталога.</p>` },
    'database.backups': { name: 'Резервные копии', content: `<p>Резервные копии защищают текущее состояние базы. Создавайте их перед большим импортом, массовыми изменениями, восстановлением или экспериментами со структурой метаданных.</p>` },
    'database.backups.create': { name: 'Создание копий', content: `<p>Создание копии сохраняет данные базы и, в зависимости от настроек, сгенерированные изображения. Очистите превью заранее, если нужен меньший архив.</p>` },
    'database.backups.restore': { name: 'Восстановление копий', content: `<p>Восстановление заменяет текущую базу данных. Сначала создайте копию текущего состояния, если может понадобиться откат.</p>` },
    'settings.about': { name: 'О приложении и регистрация', content: `<p>Вкладка содержит информацию о приложении и состоянии регистрации. Если приложение не зарегистрировано, могут действовать ограничения, например на количество элементов на странице.</p>` },
  },
  es: {
    app: { name: 'Aplicación', content: `<p>MediaChips es un catálogo local de medios. Guarda la base de datos localmente, funciona desde una interfaz de navegador y puede transmitir medios desde la dirección del servidor local que aparece en la página de inicio.</p><p>La aplicación se basa en archivos multimedia, metadatos personalizados, valores de etiqueta, filtros, listas de reproducción y el reproductor integrado.</p>` },
    'app.first_launch': { name: 'Primer inicio', content: `<p>Una buena configuración inicial es:</p><ol><li>Abra <b>Configuración → Biblioteca y etiquetas</b> y cree los campos de metadatos necesarios.</li><li>Cree al menos un campo de tipo <b>Categoría de etiquetas</b> si necesita categorías de etiquetas.</li><li>En la misma pestaña, abra <b>Tipos de medio</b> y fije campos al tipo Video.</li><li>Abra una página de medios y agregue archivos o carpetas.</li><li>Use filtros, vista y pestañas guardadas para organizar la biblioteca.</li></ol>` },
    'app.core_concepts': { name: 'Conceptos básicos', content: `<p><b>Medios</b> son archivos en la biblioteca. <b>Tipos de medio</b> definen qué extensiones pertenecen al mismo grupo.</p><p><b>Metadatos personalizados</b> definen el modelo de datos. Un <b>campo de metadatos</b> es la definición, y un <b>valor de metadatos</b> es lo que se rellena para un medio o etiqueta concretos.</p><p>Un campo de tipo <b>Categoría de etiquetas</b> crea una categoría de etiquetas. Sus etiquetas se pueden asignar a medios y a otras etiquetas.</p>` },
    ui: { name: 'Interfaz de usuario', content: `<p>La interfaz se organiza en torno al menú de navegación, la barra de la aplicación, el <b>panel de control</b> fijo en las páginas de elementos, el cajón de filtros y pestañas opcionales. En el escritorio, las páginas de medios y etiquetas usan un <b>diseño de navegador</b> de tres paneles (barra lateral, cuadrícula, Inspector). La mayoría de las acciones están disponibles desde la barra de la aplicación, el panel de control o los menús contextuales de los elementos.</p>` },
    'ui.menu': { name: 'Menú', content: `<p>El menú de navegación se agrupa en <b>Biblioteca</b> (inicio, tipos de medios, listas y marcadores opcionales), <b>Etiquetas</b> (categorías; las ocultas van bajo un spoiler) y <b>Sistema</b> (ajustes).</p><p>Los tipos de medios abren páginas de archivos. Las categorías de etiquetas abren valores de campos tipo Categoría de etiquetas. La visibilidad de listas y marcadores se controla en <b>Ajustes → Apariencia</b>.</p>` },
    'ui.useToolbarStore': { name: 'Barra de herramientas', content: `<p>La barra de la aplicación cambia según la página actual. En páginas de medios y etiquetas conserva las acciones de <b>añadir</b>, <b>seleccionar</b>, <b>pestañas</b> y <b>aleatorio</b>.</p><p>Ordenación, apariencia y filtros para páginas de elementos están en el <b>panel de control</b> fijo bajo la barra de la aplicación. El panel de apariencia cambia tamaño de tarjetas, espaciado, modo de vista y <b>elementos por página</b> (25, 50, 75, 99 o ∞ para desplazamiento infinito) de la página actual.</p>` },
    'ui.control_deck': { name: 'Panel de control', content: `<p>Cada página de elementos de medios y etiquetas tiene un <b>panel de control</b> fijo bajo la barra de la aplicación. Muestra título, recuento, ordenación, agrupación, edición de campos fijados, apariencia y filtros. El panel permanece visible al desplazarse.</p><p>Ordenación y agrupación se abren como campos completos en escritorio. En teléfonos se reducen a botones de icono para mantener una fila. Apariencia cambia tamaño de tarjetas, espaciado, modo de vista y elementos por página. Los filtros se expanden dentro del panel.</p>` },
    'ui.browser_layout': { name: 'Diseño del navegador', content: `<p>En escritorio, las páginas de medios y etiquetas usan siempre un diseño de navegador de tres paneles: barra lateral izquierda (biblioteca y etiquetas), cuadrícula central e <b>Inspector</b> a la derecha. Clic en una tarjeta para inspeccionar; doble clic para editar. Se eliminó el conmutador de diseño clásico.</p><p>Contrae o expande la barra lateral y el inspector con sus botones. La barra lateral de etiquetas admite búsqueda, expandir/contraer categorías y crear etiqueta desde la consulta de búsqueda.</p>` },
    'ui.edit_dialogs': { name: 'Diálogos de edición', content: `<p>Los diálogos de edición de medios y etiquetas usan encabezado compacto y controles más densos. El panel izquierdo de medios muestra miniatura o vista previa de vídeo con acciones de edición debajo.</p><p>El bloque de resumen (info de archivo o etiqueta, fechas, ruta, completitud) puede contraerse a una fila de resumen. Use <b>Configuración → Apariencia → Resumen detallado en el diálogo de edición</b> o alterne desde el encabezado del resumen. Opciones relacionadas: iconos de campos meta y entrada mixta de etiquetas en la misma sección Apariencia.</p>` },
    'ui.tabs': { name: 'Pestañas', content: `<p>Las pestañas mantienen abiertas páginas importantes de medios, etiquetas y filtros. Use el botón de pestaña para guardar el estado actual y volver más tarde.</p>` },
    'ui.filters': { name: 'Filtros', content: `<p>El cajón de filtros combina condiciones de archivo, campos integrados, campos fijados y etiquetas. Se pueden activar, desactivar, eliminar, guardar y cargar. Las condiciones de etiquetas admiten el modo <b>only</b> para coincidencia exclusiva.</p><p>En páginas de medios el buscador de duplicados puede sustituir los filtros y mostrar archivos similares (por fingerprint en la mayoría; por ruta en imágenes).</p>` },
    'ui.filters.local_ai': { name: 'Ayuda de IA para filtros', content: `<p><b>Ayuda de IA</b> convierte una solicitud breve en filas concretas de filtros. Todo permanece en este equipo — sin API en la nube.</p><h3>Antes de empezar</h3><ol><li>Abra <b>Configuración → Procesamiento multimedia → IA local</b>.</li><li>Active IA local y descargue el modelo una vez (~1 GB).</li><li>Espere hasta que el estado sea descargado o cargado.</li></ol><p>Hasta que el modelo esté listo, el botón <b>Ayuda de IA</b> permanece inactivo.</p><h3>En el panel de filtros</h3><ol><li>Abra filtros en modo <b>Completo</b>.</li><li>Escriba un objetivo, p. ej. <code>rating &gt; 4</code>, <code>favorite</code>, <code>not watched month</code>, <code>1080p</code> o <code>Tags: name</code>.</li><li>Haga clic en <b>Ayuda de IA</b>, revise los filtros sugeridos y luego <b>Aplicar</b>.</li><li>Haga clic en el botón principal <b>Aplicar</b> del panel de filtros para ejecutarlos en la biblioteca.</li></ol><p>Los campos meta fijados funcionan por nombre (<code>Girls: Lara</code>). Los nombres de etiquetas se resuelven a ID al aplicar. Campos o etiquetas desconocidos se omiten. Detalles en <b>Configuración → IA local</b>.</p>` },
    'ui.selection': { name: 'Modo de selección', content: `<p>El modo de selección se usa para acciones masivas. Seleccione varios medios o etiquetas y use la barra superior para editar valores de metadatos, organizar por etiqueta u otras operaciones.</p>` },
    media: { name: 'Biblioteca de medios', content: `<p>Las páginas de medios muestran archivos del tipo seleccionado. Admiten paginación o desplazamiento infinito (∞ en elementos por página), filtros, ordenación, personalización de tarjetas, arrastrar y soltar y acciones rápidas.</p>` },
    'media.adding': { name: 'Agregar medios', content: `<p>Agregue medios desde la barra superior en una página de medios. En Electron puede elegir carpetas directamente; en el navegador puede pegar rutas.</p><p>El diálogo admite comprobación de duplicados, rutas excluidas y análisis de etiquetas desde rutas. El agregado inicia una tarea de fondo visible en la lista de tareas.</p><p>Cuando termina la importación, el diálogo de resultado puede mostrar <b>Mejorar añadidos</b>: pasos opcionales como etiquetas de ruta, cuadrículas de vista previa, rostros, CLIP, capítulos, organizar por etiqueta y scrape de escenas. Use el icono de ayuda junto a cada casilla.</p>` },
    'media.adding.neighbor_tags': { name: 'Etiquetas de medios similares', content: `<p>Sugiere etiquetas de elementos ya presentes y visualmente similares (vecinos por visual hash / fingerprint).</p><p>Las coincidencias de alta confianza pueden aplicarse automáticamente; las sugerencias más débiles quedan para revisión en el diálogo de resultado. Funciona mejor cuando videos similares ya tienen buenas etiquetas.</p>` },
    'media.adding.blind_faces': { name: 'Etiquetas para rostros desconocidos', content: `<p>Tras la detección de rostros, grupos de rostros similares sin etiqueta pueden convertirse en nuevas etiquetas Person (<code>Person 1</code>, <code>Person 2</code>, …) y aplicarse al vídeo.</p><p>Requiere una categoría de personas en <b>Configuración → Mantenimiento → Reconocimiento facial</b>. Renombre esas etiquetas después en su página; añada fotos si quiere que las coincidencias futuras las reutilicen.</p>` },
    'media.adding.chapters': { name: 'Capítulos automáticos', content: `<p>Detecta cortes de escena (y señales relacionadas como silencio/títulos, cuando están disponibles) con ffmpeg y los guarda como marcas de capítulo en la línea de tiempo.</p><p>Los capítulos automáticos existentes se omiten salvo que regenere. Los favoritos manuales y las marcas con etiquetas nunca se eliminan. También puede ejecutarlo después desde <b>Configuración → Procesamiento multimedia</b>.</p>` },
    'media.adding.organize': { name: 'Organizar en carpetas de etiquetas', content: `<p>Mueve los archivos recién agregados a carpetas bajo una raíz elegida, usando su última estructura de <b>Organizar por etiqueta</b> (orden de categorías y nombres).</p><p>Confirme la raíz con cuidado: los archivos se mueven en el disco y se actualizan las rutas. Luego también puede organizar cualquier selección desde la barra en modo selección.</p>` },
    'media.parser': { name: 'Analizador de etiquetas de ruta', content: `<p>Cuando el análisis está activado, la aplicación divide nombres de carpetas y archivos por espacios, guiones bajos, guiones y puntos, y compara las palabras con nombres de etiquetas y sinónimos.</p><p>Si hay coincidencia, la etiqueta se asigna al medio. Con el analizador neuronal local, palabras similares también pueden coincidir por similitud semántica.</p><p>Las opciones se configuran en el campo de metadatos usado como categoría de etiquetas.</p><p>En el diálogo de resultado de importación, <b>Etiquetar automáticamente desde rutas</b> ejecuta el mismo analizador en los archivos recién agregados.</p>` },
    'media.adding.visual_search': { name: 'Índice de búsqueda visual', content: `<p>Crea un índice local de embeddings CLIP para vídeos y habilita <b>Find scene</b>, la búsqueda semánticamente similar y herramientas visuales relacionadas.</p><p>En el diálogo de resultado de importación, active <b>Preparar la búsqueda de escenas por descripción</b> en Mejorar. El modelo CLIP se descarga una vez (~150 MB) tras confirmarse y permanece en este equipo.</p><p>También puede completar el índice más tarde desde <b>Configuración → Mantenimiento → Índice semántico CLIP</b>. La indexación no crea etiquetas a partir de fotogramas.</p>` },
    'media.face_recognition': { name: 'Reconocimiento facial', content: `<p>El reconocimiento facial encuentra rostos en vídeos y puede adjuntar etiquetas de personas automáticamente. Todo funciona localmente. El modelo de detección SCRFD (~16 MB) y el modelo de reconocimiento InsightFace R50 (~170 MB) se descargan una vez desde ajustes o en la primera detección/inscripción/coincidencia, solo después de que confirme la descarga.</p><h3>Configuración inicial</h3><ol><li>Abra <b>Configuración → Base de datos → Reconocimiento facial</b>.</li><li>Elija una categoría de etiquetas de <b>personas</b> — cualquier categoría que almacene personas con fotos faciales. Cada persona a reconocer necesita una foto en su página de etiqueta (_main o _avatar).</li><li>Haga clic en <b>Recordar rostos de fotos</b> para que la app aprenda esas personas.</li><li>Haga clic en <b>Encontrar rostos en vídeos</b>. Con ajustes predeterminados, la coincidencia se ejecuta justo después de la detección y aplica etiquetas de personas.</li></ol><h3>Uso diario</h3><p>Tras la configuración no necesita el asistente completo cada vez:</p><ul><li>Clic derecho en un vídeo → <b>Detectar rostos</b> para escanear ese vídeo y abrir el diálogo de revisión</li><li>O la opción en el diálogo de resultado de importación</li><li>O ejecute de nuevo un escaneo de biblioteca desde Configuración</li></ul><p>Los escaneos de biblioteca almacenan embeddings faciales para coincidencia, no una galería de recortes. Las vistas previas de recortes solo se generan para el vídeo que está revisando.</p><p>Al añadir nuevas personas con fotos, ejecute de nuevo <b>Recordar rostos de fotos</b> (o reconstruya la biblioteca facial) y luego detecte/coincida.</p><h3>Consejos</h3><ul><li>Mantenga activados <b>Coincidir justo después de encontrar rostos</b> y <b>Aplicar etiquetas automáticamente</b> para el flujo más simple.</li><li>Si aparecen coincidencias falsas, suba la confianza en Avanzado o use <b>Solo sugerir</b>.</li><li>El paso 5 (coincidencia manual) solo es necesario si la coincidencia automática está desactivada o quiere remapear rostos existentes.</li></ul>` },
    'media.view': { name: 'Vista y ordenación', content: `<p>Use la ordenación para ordenar medios por nombre, ruta, fecha, valoración, campos integrados o campos de metadatos fijados. Ordenación, agrupación, apariencia y filtros están en el <b>panel de control</b> fijo bajo la barra de la aplicación; en teléfonos, ordenación y agrupación se reducen a botones de icono.</p><p>El panel de apariencia controla tamaño de tarjetas, espaciado, modo de visualización y elementos por página. Las páginas de vídeo pueden usar vista de tarjeta, línea, imagen ancha o masonry según la configuración.</p>` },
    'media.file_paths': { name: 'Rutas de archivos', content: `<p>Cada archivo guarda ruta, extensión, nombre y datos de vista previa. Si los archivos se mueven en disco, use herramientas de edición de rutas en lugar de reimportar.</p><p>La edición masiva puede encontrar un segmento de ruta y reemplazarlo en muchos registros.</p>` },
    tags: { name: 'Etiquetas', content: `<p>Las etiquetas son valores dentro de campos de tipo Categoría de etiquetas. Se pueden asignar a medios y a otras etiquetas, creando relaciones como intérprete → país o película → actor.</p>` },
    'tags.categories': { name: 'Categorías de etiquetas', content: `<p>Una categoría se crea con un campo de tipo Categoría de etiquetas. Sus ajustes controlan visibilidad en navegación, campos integrados como calificación o favorito, y campos secundarios fijados a páginas de etiquetas.</p><p>Ya no hace falta la opción <b>Marks in player</b>: cualquier etiqueta de cualquier categoría sirve para marcas del reproductor.</p>` },
    'tags.tag_page': { name: 'Página de etiqueta', content: `<p>Una página de etiqueta muestra un valor de etiqueta y los medios relacionados. Si hay campos secundarios fijados, la etiqueta puede tener imágenes, color, calificación, notas y otros valores.</p>` },
    'tags.session_focus': { name: 'Foco de sesión', content: `<p>El <b>foco de sesión</b> fija una etiqueta en la sesión actual del navegador para etiquetar medios más rápido, sin buscar la misma etiqueta una y otra vez. Mientras el foco está activo, aparece una barra sticky bajo la barra de la app.</p><h3>Iniciar el foco</h3><ul><li>Clic derecho en una tarjeta de etiqueta → <b>Focus session</b></li><li>En la página de una etiqueta, use la acción de foco en la barra o el menú contextual</li><li>Clic derecho en un chip de etiqueta fijado en una tarjeta de medio → <b>Focus session</b></li></ul><p>Elija <b>Clear focus</b> en los mismos menús, o el botón cerrar de la barra de foco, para detenerlo.</p><h3>Barra de foco</h3><ul><li>Haga clic en el chip para abrir la página de esa etiqueta</li><li><b>Tagged media</b> abre medios que ya tienen la etiqueta de foco</li><li><b>Find more to tag</b> abre medios que todavía <i>no</i> tienen esa etiqueta</li></ul><h3>Aplicar la etiqueta de foco</h3><p>Con el foco activo, los menús contextuales de medios y las acciones de selección incluyen <b>Add focus tag</b>. Úselo en una tarjeta o en una selección múltiple.</p><p>El foco solo dura la sesión actual. Cerrar la ventana o limpiar el foco lo elimina.</p>` },
    meta: { name: 'Metadatos personalizados', content: `<p>Los metadatos personalizados son el modelo de datos de la app. Cree campos para información que quiera almacenar: texto, números, fechas, calificaciones, casillas o valores de etiqueta seleccionables.</p><p>Los campos son definiciones. Los valores se rellenan después en tarjetas, diálogos de edición o páginas de etiquetas.</p>` },
    'meta.assign': { name: 'Fijar campos', content: `<p>Fijar (adjuntar) campos de metadatos decide dónde la definición de un campo queda disponible para rellenar valores.</p><p>La pantalla principal para fijar campos es <b>Configuración → Biblioteca y etiquetas → Campos de medios y etiquetas</b>. Cambie entre <b>Tipos de medio</b> y <b>Categorías de etiquetas</b>, seleccione un elemento de la lista y arrastre campos para fijar o desfijar.</p><h3>Fijar a tipos de medio</h3><p>Adjunte un campo a uno o varios tipos de medio, por ejemplo Video. Tras fijarlo, el campo aparece en tarjetas de medios, en el diálogo de edición, filtros y ordenación.</p><p>Configúrelo en el diálogo de edición del campo, en la sección <b>Fijado</b>, o en <b>Configuración → Biblioteca y etiquetas → Tipos de medio</b> al editar un tipo.</p><h3>Fijar a categorías de etiquetas</h3><p>Solo los campos de tipo <b>Categoría de etiquetas</b> pueden tener campos secundarios fijados a su categoría. Un campo secundario como País o Cumpleaños fijado a la categoría Intérpretes aparece en cada página de etiqueta de intérprete y en el diálogo de edición de etiqueta.</p><p>Abra el campo de tipo Categoría de etiquetas para editarlo y use la pestaña <b>Campos secundarios</b> en la sección <b>Fijado</b>, o use <b>Configuración → Biblioteca y etiquetas → Campos de medios y etiquetas</b> con la vista <b>Categorías de etiquetas</b>.</p><p><b>Importante:</b> quitar un fijado de un tipo de medio o categoría de etiquetas también elimina todos los valores guardados de ese campo en los medios o etiquetas afectados.</p>` },
    meta_types: { name: 'Tipos de campo', content: `<p>El tipo controla cómo se editan, muestran, filtran y ordenan los valores. Elija el tipo más simple que coincida con los datos.</p>` },
    'meta_types.tags': { name: 'Categoría de etiquetas', content: `<p>Aquí crea y configura una categoría de etiquetas. Aparecerá una página de esta categoría en el menú de navegación — añada las etiquetas en esa página. Es adecuado para géneros, personas, países, estudios, colores o cualquier clasificación reutilizable.</p><p>Las etiquetas de esta categoría se pueden vincular a marcas del reproductor sin activar una opción especial.</p>` },
    'meta_types.string': { name: 'Texto', content: `<p>Los campos de texto guardan descripciones, notas y valores libres. El editor empieza en una línea y crece con el texto (igual que los marcadores). Úselos cuando el valor no necesite reutilizarse como etiqueta.</p>` },
    'meta_types.number': { name: 'Número', content: `<p>Los campos numéricos guardan contadores, tamaños, puntuaciones y otros datos numéricos. Sirven para filtros y ordenación.</p>` },
    'meta_types.boolean': { name: 'Casilla', content: `<p>Las casillas guardan valores sí/no. Úselas para indicadores independientes de favoritos o marcadores.</p>` },
    'meta_types.rating': { name: 'Calificación', content: `<p>La calificación es un campo numérico mostrado con estrellas u otro icono. Puede configurar máximo, color, icono y medios pasos.</p>` },
    'meta_types.date': { name: 'Fecha', content: `<p>Los campos de fecha sirven para estreno, cumpleaños, última vista o archivado. Funcionan bien con filtros de fecha.</p>` },
    playlists: { name: 'Listas de reproducción', content: `<p>En la página de listas hay dos tipos:</p><ul><li><b>Listas inteligentes</b> siguen reglas de filtros guardados y se actualizan automáticamente cuando cambia la biblioteca.</li><li><b>Mis listas</b> almacenan una lista fija y ordenada manualmente de videos que usted elige.</li></ul>` },
    'playlists.smart': { name: 'Listas inteligentes', content: `<p>Las listas inteligentes son colas de reproducción dinámicas basadas en filtros guardados. No son listas fijas: se incluyen todos los videos que cumplen los filtros y el recuento se actualiza al añadir, editar o eliminar medios.</p><h3>Cómo crear una lista inteligente</h3><ol><li>Abra una página de medios de <b>video</b>.</li><li>Abra el panel de filtros y añada las condiciones necesarias: etiquetas, valoración, favoritos, datos del archivo, campos de metadatos fijados y más.</li><li>Aplique los filtros y compruebe que el resultado es correcto.</li><li>Haga clic en <b>Guardar</b> en el panel de filtros, introduzca un nombre y confirme.</li><li>El filtro guardado aparecerá en la página de listas en <b>Listas inteligentes</b>.</li></ol><h3>Reproducción</h3><p>Haga clic en la tarjeta de la lista inteligente o en el botón de reproducción de la fila. La reproducción comienza con el primer video coincidente y luego carga la cola filtrada completa en el reproductor. Use el panel de lista del reproductor para anterior/siguiente.</p><h3>Actualizar criterios</h3><p>Para cambiar qué videos se incluyen, abra la página de video, cargue el filtro guardado desde los chips de filtros, ajuste las condiciones y guarde de nuevo. Los filtros guardados con nombre para el tipo Video siguen apareciendo como listas inteligentes.</p>` },
    'playlists.manual': { name: 'Listas manuales', content: `<p>Las listas manuales son colas de reproducción guardadas que usted crea. Use <b>Añadir nueva lista</b> para crear una y añada videos desde el menú contextual de las tarjetas de medios.</p><p>La tarjeta muestra miniaturas de los primeros videos. Haga clic en miniaturas para reproducir desde el primer elemento o en el nombre para editar la lista, renombrarla o exportarla. El reproductor usa la lista para anterior/siguiente.</p>` },
    markers: { name: 'Marcadores', content: `<p>Los marcadores son momentos guardados de videos. La página de marcadores los reúne de toda la biblioteca y los muestra como tarjetas con desplazamiento infinito.</p><p>En el reproductor puede crear un favorito, un marcador (incluidos capítulos) o asociar <b>cualquier etiqueta de cualquier categoría</b>. Vuelva a ellos desde esta página o el panel del reproductor.</p>` },
    player: { name: 'Reproductor de video', content: `<p>El reproductor integrado admite controles, listas, marcas, miniaturas, edición de metadatos y eliminación. Está pensado para trabajar con videos dentro del catálogo, no solo verlos.</p>` },
    'player.formats': { name: 'Formatos compatibles', content: `<p>El reproductor usa el motor del navegador para reproducir directamente archivos compatibles como MP4 (H.264 + AAC) y WebM (VP8/VP9 + Opus).</p><p>Con <strong>Transcodificar formatos no compatibles</strong> activado, MKV, AVI, WMV, HEVC y otros formatos incompatibles se convierten en vivo con FFmpeg en fragmentos cortos mientras ves el video. La reproducción suele empezar en pocos segundos.</p><p><strong>Importante:</strong> la transcodificación en vivo usa mucha CPU. Si la reproducción directa falla y la transcodificación está activada, la vista previa al pasar el cursor puede intentar una vez el flujo convertido. Para formatos sin vista previa, abre el reproductor integrado.</p><h3>Formatos recomendados</h3><ul><li>MP4 con video H.264 y audio AAC.</li><li>WebM con video VP8/VP9 y audio Opus.</li></ul>` },
    'player.hotkeys': { name: 'Atajos del reproductor', content: playerHotkeys.es },
    'player.marks_playlists': { name: 'Marcas y listas', content: `<p>El reproductor puede mostrar la lista actual y el panel de marcas. Las marcas guardan momentos importantes — favoritos, marcadores/capítulos o una marca con cualquier etiqueta — y las listas controlan el orden de reproducción.</p><p>El fotograma actual puede guardarse como miniatura y los valores de metadatos pueden editarse desde el reproductor.</p>` },
    sets: { name: 'Ajustes', content: `<p>Los ajustes se organizan en pestañas: General, Apariencia, Biblioteca, Archivos, Base de datos, Complementos y Acerca de. El reproductor y las vistas previas están en General. Los extractores Adult aparecen en Complementos cuando el complemento Adult está activado.</p>` },
    'settings.general': { name: 'General', content: `<p>La configuración general controla idioma, acceso navegador/LAN, comportamiento de filtros, conteo de vistas, comportamiento en bandeja, protección por contraseña, reproductor de vídeo integrado, vistas previas en tarjetas de vídeo e IA local opcional. La dirección del servidor local en la página de inicio puede copiarse para acceder desde otro dispositivo.</p><p>Active el acceso LAN para abrir el catálogo desde teléfonos en la misma red; en un navegador también puede instalar MediaChips como PWA (Añadir a pantalla de inicio).</p>` },
    'settings.general.app': { name: 'App y red', content: `<p>En <b>Configuración → General</b> controla el acceso LAN, la URL del servidor local mostrada para otros dispositivos y puede instalar MediaChips como PWA.</p><p>Vea también <b>Acceso LAN desde el teléfono</b> e <b>Instalar como app (PWA)</b>.</p>` },
    'settings.general.lan_phone': { name: 'Acceso LAN desde el teléfono', content: `<p>Active <b>Permitir acceso LAN</b> en <b>Configuración → General</b> para abrir el catálogo desde teléfonos en la misma red. Copie la URL del servidor local desde la página de inicio o la configuración general al navegador del teléfono.</p><p>Con acceso LAN activado, la página de inicio muestra consejos para el teléfono: instalar/añadir a pantalla de inicio. Si la shell instalada parece obsoleta, fuerce la actualización (o borre datos del sitio / reinstale la PWA) en el teléfono.</p>` },
    'settings.general.pwa_install': { name: 'Instalar como app (PWA)', content: `<p>En un navegador (no la app Electron de escritorio), MediaChips puede registrarse como Progressive Web App. Use <b>Instalar app</b> cuando el navegador lo ofrezca, o menú del navegador → Añadir a pantalla de inicio.</p><p>La instalación suele requerir HTTPS (o un proxy inverso). Si el teléfono queda atascado en una shell de UI antigua tras una actualización, fuerce la actualización o borre datos del sitio / reinstale la PWA.</p>` },
    'settings.general.locale': { name: 'Idioma', content: `<p>Elija el idioma de la interfaz en <b>Configuración → General</b>. El cambio se aplica a toda la interfaz y a la ayuda integrada donde existan traducciones.</p>` },
    'settings.general.login': { name: 'Protección con contraseña', content: `<p>Bloqueo opcional con contraseña para la app y la interfaz del navegador. Si está activado, al abrir MediaChips se pedirá la contraseña definida aquí.</p>` },
    'settings.general.player': { name: 'Reproductor de video', content: `<p>Las opciones del reproductor integrado están en <b>Ajustes → Visualización</b>: reproductor del sistema, ventana separada, restaurar posición, transcodificación y controles relacionados.</p><p>Véase también <b>Formatos compatibles</b> y <b>Atajos del reproductor</b>.</p>` },
    'settings.general.local_ai': { name: 'IA local', content: `<p>La IA local es un asistente opcional en el dispositivo (Qwen2.5 1.5B, unos 1 GB). Responde en el idioma de la interfaz, usa documentación integrada para preguntas de cómo hacer y nunca llama a servicios de IA en la nube.</p><h3>Configuración</h3><ol><li>Abra <b>Configuración → Procesamiento multimedia → IA local</b>.</li><li>Active <b>Activar IA local</b>.</li><li>Haga clic en <b>Descargar modelo</b> y espere hasta que el estado esté listo.</li></ol><p>Cargar el modelo usa unos 2–3 GB de RAM.</p><h3>Dónde usarla</h3><ul><li><b>Chat</b> — menú Ayuda → IA local, o <b>Abrir chat</b> en ajustes cuando el modelo esté listo.</li><li><b>Filtros</b> — escriba un objetivo y use <b>Ayuda de IA</b>, luego aplique las filas sugeridas.</li><li><b>Constructor regex</b> — pida un patrón y aplique o descarte la sugerencia.</li><li><b>Asistencia de metadatos</b> — ayuda opcional donde se muestra el panel de IA local.</li></ul><p>Si <b>Ayuda de IA</b> está atenuada, el modelo aún no está activado o descargado.</p>` },
    'settings.appearance': { name: 'Apariencia', content: `<p>Los ajustes de apariencia controlan modo oscuro, colores del tema, tarjetas, diseño de página (incluidas listas de reproducción/marcadores en navegación y chips de filtros guardados), el conmutador de <b>resumen detallado en el diálogo de edición</b>, páginas visibles de paginación y modo SFW. La apariencia a nivel de página, como tamaño de tarjetas y elementos por página, también puede cambiarse desde el panel de control en páginas de medios y etiquetas.</p>` },
    'settings.appearance.theme': { name: 'Modo oscuro', content: `<p>Elija tema claro, oscuro o del sistema en <b>Configuración → Apariencia</b>. Sistema sigue la preferencia del SO.</p>` },
    'settings.appearance.colors': { name: 'Colores del tema', content: `<p>Establezca colores de acento primarios y secundarios de la interfaz en <b>Configuración → Apariencia</b>.</p>` },
    'settings.appearance.cards': { name: 'Tarjetas', content: `<p>Densidad de tarjetas y qué campos aparecen en tarjetas de medios y etiquetas. Configure valores predeterminados en <b>Configuración → Apariencia</b>; el tamaño de tarjeta por página también está disponible desde el panel de control.</p>` },
    'settings.appearance.page': { name: 'Diseño de página', content: `<p>Opciones de diseño de página en <b>Configuración → Apariencia</b>:</p><ul><li><b>Conjuntos de filtros guardados</b> — mostrar chips de aplicación rápida bajo el título de página.</li><li><b>Botón de acción rápida</b> — botón flotante con acciones de la barra de la aplicación.</li><li><b>Iconos de campos de metadatos</b> en el diálogo de edición.</li><li><b>Resumen detallado en el diálogo de edición</b> — si el resumen comienza expandido.</li><li><b>Campo combinado de etiquetas</b> — una entrada de etiquetas en lugar de un campo por categoría.</li><li><b>Iconos en chips de filtros</b>.</li><li><b>Tamaño del espaciado</b> entre elementos (XS–XL).</li><li><b>Páginas visibles</b> en la paginación (5–15).</li></ul>` },
    'settings.appearance.editing_overview': { name: 'Resumen en el diálogo de edición', content: `<p>Controla si el panel de resumen en diálogos de edición de medios/etiquetas comienza expandido. Contraído, ve un resumen breve y progreso de relleno; expándalo para ver estadísticas completas, fechas y ruta del archivo.</p><p>Interruptor en <b>Configuración → Apariencia → Diseño de página</b>. Cambiarlo desde cualquier diálogo de edición actualiza la preferencia global para todos los diálogos de edición.</p>` },
    'settings.appearance.sfw': { name: 'Modo SFW', content: `<p>El modo SFW oculta o difumina miniaturas sensibles para una visualización más segura en entornos compartidos o públicos. En <b>Configuración → Apariencia</b>.</p>` },
    'settings.video': { name: 'Video', content: `<p>Las opciones de reproductor y vista previa están en <b>Ajustes → General</b>: reproductor del sistema, ventana separada, restaurar posición, miniaturas estáticas, reproducción al pasar el cursor, transcodificación y opciones relacionadas.</p>` },
    'settings.library': { name: 'Biblioteca', content: `<p>Define la estructura del catálogo: campos de metadatos, tipos de medios, fijación de campos y etiquetas rápidas desde rutas.</p>` },
    'media.types': { name: 'Tipos de medio', content: `<p>Los tipos de medio agrupan archivos por extensión y deciden qué campos están disponibles en sus páginas. Video es el tipo principal compatible.</p><p>Abra un tipo para cambiar campos fijados y visibilidad en navegación.</p>` },
    'settings.files': { name: 'Archivos', content: `<p>Gestiona la edición masiva de rutas y carpetas vigiladas. El relleno de fingerprint, archivos perdidos y previews están en <b>Ajustes → Fuentes e importación</b>.</p>` },
    'sets.tools.quick_tags': { name: 'Etiquetas rápidas', content: `<p>Etiquetas rápidas analiza palabras comunes de rutas y ayuda a crear valores de etiqueta más rápido. Es útil tras importar una biblioteca con nombres significativos.</p>` },
    'settings.library.parse_tags': { name: 'Analizar etiquetas de la biblioteca', content: `<p>Herramientas en <b>Configuración → Biblioteca y etiquetas</b> para analizar etiquetas desde rutas de archivos y carpetas en toda la biblioteca. Útil tras importar medios con nombres de ruta significativos.</p>` },
    'sets.tools.bulk_paths': { name: 'Edición masiva de rutas', content: `<p>La edición masiva busca registros por fragmento de ruta y muestra el reemplazo antes de aplicarlo. Úsela después de mover una carpeta o cambiar unidad.</p>` },
    'settings.files.folder_tags': { name: 'Etiquetas de carpetas', content: `<p>Asigna etiquetas según la estructura de carpetas al añadir medios. Configure en <b>Configuración → Archivos</b>.</p>` },
    'sets.tools.watched_folders': { name: 'Carpetas vigiladas', content: `<p>Las carpetas vigiladas escanean directorios configurados y agregan archivos nuevos automáticamente. El escaneo puede ser lento en carpetas grandes, así que elija solo las necesarias.</p><p>Vigilar cambios en la carpeta. Se mostrarán archivos nuevos y perdidos. Puede funcionar lentamente en procesadores débiles y medios de almacenamiento lentos con muchos archivos.</p><h3>¿En qué se diferencian las carpetas vigiladas de la exploración de carpetas?</h3><p>En las carpetas vigiladas se buscan archivos nuevos y perdidos. La página de carpetas y los selectores funcionan aparte: solo abren las ubicaciones disponibles para MediaChips. Añadir una carpeta vigilada no cambia esas ubicaciones.</p><p>Las ubicaciones disponibles para explorar dependen del dispositivo y de la configuración. Puede ver la lista actual en la página de carpetas y en los selectores de carpetas.</p><p>En Docker son las carpetas montadas en <code>/media</code> o indicadas en <code>MEDIA_CHIPS_MEDIA_ROOTS</code>.</p>` },
    'settings.files.content_hash': { name: 'Fingerprints de deduplicación', content: `<p>Vea <b>Base de datos → Fingerprints de deduplicación</b>. Los fingerprints híbridos sustituyeron las herramientas separadas de content hash y oshash.</p>` },
    'database.fingerprint': { name: 'Fingerprints de deduplicación', content: `<p>El relleno crea fingerprints híbridos para detectar duplicados: oshash para videos y archivos grandes, SHA-256 para medios no video más pequeños. Los archivos nuevos suelen obtenerlos al importar; ejecute el relleno para medios antiguos. También se usan para coincidencia de escenas y recuperación de archivos movidos.</p>` },
    'database.video_codec': { name: 'Relleno de códec de video', content: `<p>Escanea vídeos para almacenar metadatos de códec usados por filtros y decisiones del reproductor. Ejecute desde <b>Configuración → Base de datos</b> para medios antiguos sin info de códec.</p>` },
    'settings.files.find_missing': { name: "Restaurar rutas de archivos movidos", content: `<p>Escanea carpetas en unidades conectadas para encontrar archivos que coincidan con medios de ruta rota. Las coincidencias fuertes usan hashes/fingerprints; las de tamaño solo si el nombre también coincide.</p>` },
    'settings.files.generated_previews': { name: 'Vistas previas generadas', content: `<p>Generar o borrar miniaturas, cuadrículas e imágenes de marcadores en disco. La generación se ejecuta en tareas de fondo. En <b>Configuración → Mantenimiento</b> también hay generación de miniaturas de imagen y limpieza.</p>` },
    'settings.files.image_thumbs': { name: 'Miniaturas de imágenes', content: `<p>Genera miniaturas para tipos de medios de imagen. La generación se ejecuta como tarea en segundo plano desde <b>Configuración → Base de datos</b>.</p>` },
    'settings.files.detect_faces': { name: 'Reconocimiento facial', content: `<p>Punto de entrada en <b>Configuración → Base de datos</b> para detección y coincidencia facial. Vea el artículo completo <b>Reconocimiento facial</b> para configuración y uso diario.</p>` },
    'settings.files.clear_generated': { name: 'Borrar imágenes generadas', content: `<p>Elimina vistas previas y miniaturas generadas del disco para reducir copias de seguridad. Puede regenerarlas después desde <b>Configuración → Mantenimiento</b>.</p>` },
    'settings.database.library_reset': { name: 'Restablecer biblioteca', content: `<p>En <b>Configuración → Mantenimiento</b>, Restablecer biblioteca vacía medios por tipo (o todos) y etiquetas por categoría (o todas las etiquetas y categorías). No es la Papelera: por defecto los elementos van allí, con borrado permanente opcional. Borrar archivos solo aplica a medios. Los tipos de medios, otros campos, asignaciones restantes y ajustes se conservan.</p>` },
    'sets.tools.video_preview': { name: 'Vista previa de video', content: `<p>Las vistas previas incluyen miniaturas, cuadrículas, fotogramas de línea de tiempo y reproducción al pasar el cursor. La generación se ejecuta en tareas de fondo y las tarjetas se actualizan al finalizar.</p><p>Con la vista previa grande activada, haga clic derecho sobre ella para usar el fotograma actual como miniatura del video.</p><p>Borrar imágenes generadas reduce el tamaño de copias, pero las vistas deberán generarse otra vez.</p>` },
    'settings.plugins': { name: 'Complementos', content: `<p>Lista complementos instalados y empaquetados, permite activarlos o desactivarlos e instalar packs desde zip o carpeta. Las builds de tienda pueden no incluir Adult; descargue el zip en mediachips.app e instálelo aquí.</p><p>Con el complemento Adult activo, su configuración de extractor aparece en esta pestaña.</p>` },
    'settings.plugins.list': { name: 'Plugins instalados', content: `<p>Active o desactive plugins instalados e instale paquetes desde un zip o carpeta en <b>Configuración → Plugins</b>.</p>` },
    data_scraper: { name: 'Extractor de datos', content: `<p>Los extractores Adult (intérpretes y escenas) están en el complemento opcional Adult bajo <b>Configuración → Plugins</b>. Introduzca la clave de ThePornDB, mapee campos y extraiga desde una etiqueta de intérprete o un video.</p><p><b>Intérpretes:</b> cree un campo tipo Categoría de etiquetas, fije campos destino, configure el mapeo, abra la etiqueta y use <b>Extraer información</b>.</p><p><b>Escenas:</b> los videos necesitan fingerprint (oshash). Use buscar escena / auto-scrape para coincidir por fingerprint o título y transferir etiquetas, póster y marcadores opcionales.</p>` },
    database: { name: 'Base de datos', content: `<p>Gestiona bases locales, copias, carpeta de datos y mantenimiento: fingerprints, códecs de video, archivos perdidos y generación/limpieza de previews.</p>` },
    'database.open_folder': { name: 'Abrir carpeta de datos', content: `<p>Abre el directorio de datos de la aplicación que contiene bases de datos y archivos generados. Disponible en <b>Configuración → Base de datos</b>.</p>` },
    'database.add': { name: 'Agregar base de datos', content: `<p>Puede crear varias bases y cambiar entre ellas. Es útil para bibliotecas separadas o para probar una estructura nueva sin tocar el catálogo principal.</p>` },
    'database.backups': { name: 'Copias de seguridad', content: `<p>Las copias protegen el estado actual. Cree copias antes de grandes importaciones, ediciones masivas, restauraciones o experimentos con metadatos.</p>` },
    'database.backups.create': { name: 'Crear copias', content: `<p>Crear una copia guarda datos y, según configuración, imágenes generadas. Elimine vistas previas antes si necesita un archivo más pequeño.</p>` },
    'database.backups.restore': { name: 'Restaurar copias', content: `<p>Restaurar reemplaza la base actual. Cree antes una copia del estado actual si puede necesitar volver a él.</p>` },
    'settings.about': { name: 'Acerca de y registro', content: `<p>La pestaña contiene información de la app y estado de registro. Si la app no está registrada, pueden aplicarse límites, como cantidad de elementos por página.</p>` },
  },
  cn: {
    app: { name: '应用', content: `<p>MediaChips 是本地媒体目录。它在本地保存数据库，通过浏览器界面工作，并可从首页显示的本地服务器地址传输媒体。</p><p>应用围绕媒体文件、自定义元数据、标签值、筛选器、播放列表和内置视频播放器组织。</p>` },
    'app.first_launch': { name: '首次启动', content: `<p>建议的初始设置流程：</p><ol><li>打开 <b>设置 → 媒体库与标签</b> 并创建需要的元数据字段。</li><li>如果需要标签分类，至少创建一个 <b>标签分类</b> 类型字段。</li><li>在同一标签页中打开 <b>媒体类型</b>，将字段固定到视频类型。</li><li>打开媒体页面并添加文件或文件夹。</li><li>使用筛选器、视图设置和标签页组织媒体库。</li></ol>` },
    'app.core_concepts': { name: '核心概念', content: `<p><b>媒体</b>是库中的文件。<b>媒体类型</b>定义哪些扩展名属于同一组。</p><p><b>自定义元数据</b>定义数据模型。<b>元数据字段</b>是定义，<b>元数据值</b>是某个媒体或标签中填写的值。</p><p><b>标签分类</b>类型字段会创建标签分类，其中的标签可分配给媒体和其他标签。</p>` },
    ui: { name: '用户界面', content: `<p>界面围绕导航菜单、应用栏、项目页面上固定的<b>控制面板</b>、筛选抽屉和可选标签页组织。在桌面上，媒体和标签页面使用三栏<b>浏览器布局</b>（侧边栏、网格、检查器）。大多数操作可从应用栏、控制面板或项目上下文菜单中使用。</p>` },
    'ui.menu': { name: '菜单', content: `<p>导航菜单分为 <b>媒体库</b>（首页、媒体类型，可选播放列表与标记）、<b>标签</b>（标签分类；隐藏项在折叠区内）和 <b>系统</b>（设置）。</p><p>媒体类型打开文件页；标签分类打开“标签分类”类型字段的值。播放列表与标记是否显示可在 <b>设置 → 外观</b> 中配置。</p>` },
    'ui.useToolbarStore': { name: '工具栏', content: `<p>应用栏随当前页面变化。在媒体和标签页面上保留<b>添加</b>、<b>选择</b>、<b>标签页</b>和<b>随机</b>操作。</p><p>项目页面的排序、外观和筛选位于应用栏下方固定的<b>控制面板</b>中。外观面板可更改当前页面的卡片大小、间距、视图模式和<b>每页项目数</b>（25、50、75、99 或 ∞ 无限滚动）。</p>` },
    'ui.control_deck': { name: '项目控制栏', content: `<p>每个媒体和标签项目页面在应用栏下方都有固定的<b>控制面板</b>。显示页面标题、项目数量、排序、分组、编辑固定字段、外观和筛选。滚动时面板保持可见。</p><p>在桌面上排序和分组以完整字段打开。在手机上折叠为图标按钮以保持单行。外观更改卡片大小、间距、视图模式和每页项目数。筛选在面板内展开。</p>` },
    'ui.browser_layout': { name: '浏览器布局', content: `<p>在桌面上，媒体和标签页面始终使用三栏浏览器布局：左侧边栏（库和标签）、中间网格和右侧<b>检查器</b>。单击卡片检查；双击编辑。经典布局切换已移除。</p><p>使用面板按钮折叠或展开侧边栏和检查器。标签侧边栏支持搜索、展开/折叠分类以及从搜索查询创建标签。</p>` },
    'ui.edit_dialogs': { name: '编辑对话框', content: `<p>媒体和标签编辑对话框使用紧凑标题和更密集的控制项。左侧媒体面板显示缩略图或视频预览，下方为编辑操作。</p><p>概览块（文件或标签信息、日期、路径、完成度）可折叠为单行摘要。使用<b>设置 → 外观 → 编辑对话框详细概览</b>，或在概览标题处切换。相关选项：同一外观部分中的元字段图标和混合标签输入。</p>` },
    'ui.tabs': { name: '标签页', content: `<p>标签页可保持重要媒体页、标签页和筛选页打开。使用工具栏上的标签页按钮保存当前页面状态，稍后返回。</p>` },
    'ui.filters': { name: '筛选', content: `<p>筛选用抽屉可组合文件数据、内置字段、已固定元数据字段与标签条件。筛选可启用、禁用、删除、保存与加载。标签条件支持 <b>only</b> 模式以要求独占匹配。</p><p>在媒体页，重复项查找可暂时替换常规筛选并显示可能的重复文件（多数媒体按 fingerprint，图片按路径）。</p>` },
    'ui.filters.local_ai': { name: '筛选器 AI 帮助', content: `<p><b>AI 帮助</b>将简短请求转换为具体的筛选行。全部在本机运行 — 无云端 API。</p><h3>开始之前</h3><ol><li>打开<b>设置 → 媒体处理 → 本地 AI</b>。</li><li>启用本地 AI 并下载模型一次（约 1 GB）。</li><li>等待状态为已下载或已加载。</li></ol><p>模型就绪前，<b>AI 帮助</b>按钮保持不可用。</p><h3>在筛选面板中</h3><ol><li>以<b>完整</b>模式打开筛选。</li><li>输入目标，例如 <code>rating &gt; 4</code>、<code>favorite</code>、<code>not watched month</code>、<code>1080p</code> 或 <code>Tags: name</code>。</li><li>点击<b>AI 帮助</b>，查看建议的筛选，然后<b>应用</b>。</li><li>点击筛选面板上的主<b>应用</b>按钮以在库上运行。</li></ol><p>固定的元字段按名称工作（<code>Girls: Lara</code>）。应用时标签名称会解析为 ID。未知字段或标签会跳过。设置详情见<b>设置 → 本地 AI</b>。</p>` },
    'ui.selection': { name: '选择模式', content: `<p>选择模式用于批量操作。选择多个媒体或标签后，可使用顶部栏编辑元数据值、按标签整理或执行其他批量操作。</p>` },
    media: { name: '媒体库', content: `<p>媒体页显示所选类型的文件。支持分页或无限滚动（每页项目选 ∞）、筛选、排序、卡片自定义、拖放添加与快捷操作。</p>` },
    'media.adding': { name: '添加媒体', content: `<p>在媒体页面的顶部栏添加媒体。在 Electron 中可直接选择文件夹；在浏览器中可粘贴路径。</p><p>添加对话框支持重复检查、排除路径和从路径解析标签。添加会启动后台任务，可在任务列表中查看。</p><p>导入完成后，结果对话框可能显示 <b>完善已添加文件</b>——可选步骤包括路径标签、预览网格、人脸、CLIP、章节、按标签整理以及场景抓取。每个复选框旁都有帮助图标。</p>` },
    'media.adding.neighbor_tags': { name: '来自相似媒体的标签', content: `<p>根据库中已有的视觉相似条目（visual hash / fingerprint 近邻）建议标签。</p><p>高置信度重叠可自动应用；较低置信度的建议保留在结果对话框中供复查。当相似视频已有良好标签时效果更好。</p>` },
    'media.adding.blind_faces': { name: '未知人脸标签', content: `<p>人脸检测后，相似且未标注的人脸组可成为新的 Person 标签（<code>Person 1</code>、<code>Person 2</code>…）并应用到视频。</p><p>需在 <b>设置 → 维护 → 人脸识别</b> 中设置人物分类。之后可在标签页重命名；若希望以后匹配复用，请添加照片。</p>` },
    'media.adding.chapters': { name: '自动章节', content: `<p>用 ffmpeg 检测场景切换（以及可用时的静音/字幕等线索），并保存为时间线章节标记。</p><p>除非重新生成，否则会跳过已有自动章节。手动书签和带标签的标记不会被删除。也可稍后在 <b>设置 → 媒体处理</b> 中运行。</p>` },
    'media.adding.organize': { name: '整理到标签文件夹', content: `<p>按上次 <b>按标签整理</b> 的结构（分类顺序与命名），将刚添加的文件移动到所选根目录下的文件夹。</p><p>请仔细确认根目录——文件会在磁盘上移动，媒体路径会更新。之后也可在选择模式下用顶部栏整理任意选中项。</p>` },
    'media.parser': { name: '路径标签解析器', content: `<p>启用标签解析后，应用会按空格、下划线、短横线和点号拆分文件夹名和文件名，并与标签名称和同义词比较。</p><p>如果找到匹配，标签会分配给媒体文件。启用本地神经解析器后，相似词也可按语义相似度匹配。</p><p>解析器选项在用作标签分类的元数据字段设置中配置。</p><p>在导入结果对话框中，<b>从路径自动打标签</b> 会对刚添加的文件运行同一解析器。</p>` },
    'media.adding.visual_search': { name: '视觉搜索索引', content: `<p>为视频构建本地 CLIP 嵌入索引，以便使用 <b>Find scene</b>、语义相似搜索及相关视觉工具。</p><p>在导入结果对话框的「完善」中启用 <b>准备按描述搜索场景</b>。CLIP 模型经确认后下载一次（约 150 MB），并保存在本机。</p><p>也可稍后在 <b>设置 → 维护 → CLIP 语义索引</b> 中补全索引。索引不会根据画面创建标签。</p>` },
    'media.face_recognition': { name: '人脸识别', content: `<p>人脸识别在视频中查找人脸并可自动附加人物标签。全部在本地运行。SCRFD 检测模型（约 16 MB）和 InsightFace R50 识别模型（约 170 MB）在设置中或首次检测/登记/匹配时下载一次，且仅在您确认下载后进行。</p><h3>一次性设置</h3><ol><li>打开<b>设置 → 处理与维护 → 人脸识别</b>。</li><li>选择<b>人物</b>标签分类 — 任何存储带人脸照片的人的分类。每个要识别的人在其标签页上需要照片（_main 或 _avatar）。</li><li>点击<b>从照片记住人脸</b>让应用学习这些人。</li><li>点击<b>在视频中查找人脸</b>。默认设置下，匹配在检测后立即运行并应用人物标签。</li></ol><h3>日常使用</h3><p>设置完成后不必每次都使用完整向导：</p><ul><li>右键视频 → <b>检测人脸</b>扫描该视频并打开审查对话框</li><li>或在导入结果对话框中使用该选项</li><li>或在设置中再次运行库扫描</li></ul><p>库扫描存储用于匹配的人脸嵌入，而非裁剪图库。裁剪预览仅为正在审查的视频生成。</p><p>添加带照片的新人物时，再次运行<b>从照片记住人脸</b>（或重建人脸库），然后检测/匹配。</p><h3>提示</h3><ul><li>为最简单的工作流保持<b>找到人脸后立即匹配</b>和<b>自动应用标签</b>开启。</li><li>如出现错误匹配，在高级选项中提高置信度或使用<b>仅建议</b>。</li><li>步骤 5（手动匹配）仅在自动匹配关闭或要重新匹配现有人脸时需要。</li></ul>` },
    'media.view': { name: '视图与排序', content: `<p>使用排序按名称、文件路径、日期、评分、内置字段或固定元数据字段排列媒体。排序、分组、外观和筛选位于应用栏下方固定的<b>控制面板</b>；在手机上排序和分组折叠为图标按钮。</p><p>外观面板控制卡片大小、间距、显示模式和每页项目数。视频页面可根据设置使用卡片、行、宽图或瀑布流视图。</p>` },
    'media.file_paths': { name: '文件路径', content: `<p>每个媒体文件保存路径、扩展名、文件名和生成的预览数据。如果磁盘上的文件移动了，请使用路径编辑工具，而不是重新导入。</p><p>批量路径编辑可查找路径片段并在多条媒体记录中替换。</p>` },
    tags: { name: '标签', content: `<p>标签是“标签分类”类型字段中的值。标签可分配给媒体文件和其他标签，从而建立例如表演者 → 国家、电影 → 演员这样的关系。</p>` },
    'tags.categories': { name: '标签分类', content: `<p>标签分类由“标签分类”类型元数据字段创建。分类设置控制导航可见性、评分或收藏等内置字段，以及标签页面上的子字段。</p><p>不再需要单独的 <b>Marks in player</b> 选项——任意分类中的任意标签都可用于播放器标记。</p>` },
    'tags.tag_page': { name: '标签页面', content: `<p>标签页面显示一个标签值及其关联媒体。如果固定了子字段，标签也可以拥有图片、颜色、评分、备注和其他值。</p>` },
    'tags.session_focus': { name: '会话焦点', content: `<p><b>会话焦点</b>会在当前浏览器会话中固定一个标签，方便快速给媒体打标，而不必反复查找同一个标签。焦点启用时，应用栏下方会出现粘性焦点条。</p><h3>开始焦点</h3><ul><li>右键标签卡片 → <b>Focus session</b></li><li>在标签页的工具栏或上下文菜单中使用焦点操作</li><li>右键媒体卡片上的固定标签芯片 → <b>Focus session</b></li></ul><p>在相同菜单中选择 <b>Clear focus</b>，或点击焦点条上的关闭按钮即可结束。</p><h3>焦点条</h3><ul><li>点击标签芯片打开该标签页</li><li><b>Tagged media</b> 打开已有该焦点标签的媒体</li><li><b>Find more to tag</b> 打开<i>尚未</i>拥有该焦点标签的媒体</li></ul><h3>应用焦点标签</h3><p>焦点启用时，媒体上下文菜单和选择操作会提供 <b>Add focus tag</b>。可对单张卡片或多选快速添加该标签。</p><p>焦点仅保存在当前会话中。关闭窗口或清除焦点后会消失。</p>` },
    meta: { name: '自定义元数据', content: `<p>自定义元数据是应用的数据模型。创建字段来保存文本、数字、日期、评分、复选框或可选择标签值。</p><p>字段是定义。具体值之后在媒体卡片、编辑对话框或标签页面中填写。</p>` },
    'meta.assign': { name: '固定元数据字段', content: `<p>固定（附加）元数据字段决定字段定义在何处可用于填写值。</p><p>管理固定的主要界面是 <b>设置 → 媒体库与标签 → 媒体和标签字段</b>。在 <b>媒体类型</b> 和 <b>标签分类</b> 之间切换，从列表中选择项目并拖放字段进行固定或取消固定。</p><h3>固定到媒体类型</h3><p>将字段附加到一个或多个媒体类型，例如视频。固定后，该字段会出现在媒体卡片、媒体编辑对话框、筛选器和排序中。</p><p>可在元数据字段编辑对话框的 <b>已固定</b> 部分配置，或在编辑媒体类型时通过 <b>设置 → 媒体库与标签 → 媒体类型</b> 配置。</p><h3>固定到标签分类</h3><p>只有 <b>标签分类</b> 类型字段可以将其子字段固定到对应分类。例如将国家或生日固定到表演者分类后，该分类下每个标签页面和标签编辑对话框中都会显示这些字段。</p><p>打开标签分类字段进行编辑，并在 <b>已固定</b> 部分使用 <b>子字段</b> 标签页，或使用 <b>设置 → 媒体库与标签 → 媒体和标签字段</b> 中的 <b>标签分类</b> 视图。</p><p><b>重要：</b>从媒体类型或标签分类取消固定时，也会删除受影响媒体或标签中该字段的所有已保存值。</p>` },
    meta_types: { name: '字段类型', content: `<p>字段类型控制值如何编辑、显示、筛选和排序。请选择最符合数据的简单类型。</p>` },
    'meta_types.tags': { name: '标签分类', content: `<p>在这里创建并设置标签分类。导航菜单中会出现该分类的页面——请在该页面上添加标签。适合流派、人物、国家、工作室、颜色或任何可复用分类。</p><p>该分类中的标签可绑定到播放器标记，无需启用特殊 marks 选项。</p>` },
    'meta_types.string': { name: '文本', content: `<p>文本字段保存描述、备注和自由值。编辑器从一行开始，并随文本增高（与书签相同）。当值不需要作为标签复用时使用。</p>` },
    'meta_types.number': { name: '数字', content: `<p>数字字段保存计数、大小、分数或其他数值，可用于筛选和排序。</p>` },
    'meta_types.boolean': { name: '复选框', content: `<p>复选框保存是/否值。适合与收藏或书签无关的标志。</p>` },
    'meta_types.rating': { name: '评分', content: `<p>评分是以星星或其他图标显示的数字字段。可配置最大值、颜色、图标和半步。</p>` },
    'meta_types.date': { name: '日期', content: `<p>日期字段适合发布日期、生日、最后观看日期或归档日期，也适合日期筛选。</p>` },
    playlists: { name: '播放列表', content: `<p>播放列表页面有两种类型：</p><ul><li><b>智能播放列表</b>遵循已保存的筛选规则，并会在媒体库变化时自动更新。</li><li><b>我的播放列表</b>存储您自行选择、手动排序的固定视频列表。</li></ul>` },
    'playlists.smart': { name: '智能播放列表', content: `<p>智能播放列表是基于已保存筛选条件的动态播放队列。它不是固定列表：所有符合筛选条件的视频都会包含在内，数量会随媒体的添加、编辑或删除而更新。</p><h3>如何创建智能播放列表</h3><ol><li>打开<b>视频</b>媒体页面。</li><li>打开筛选面板并添加所需条件：标签、评分、收藏、文件数据、固定的元数据字段等。</li><li>应用筛选并确认结果正确。</li><li>在筛选面板中点击<b>保存</b>，输入名称并确认。</li><li>已保存的筛选会出现在播放列表页面的<b>智能播放列表</b>部分。</li></ol><h3>播放</h3><p>点击智能播放列表卡片或列表行中的播放按钮。播放会从第一个匹配的视频开始，然后将完整筛选队列加载到播放器。使用播放器中的播放列表面板进行上一个/下一个导航。</p><h3>更新条件</h3><p>要更改包含的视频，请打开视频页面，从筛选芯片加载已保存的筛选，调整条件后再次保存。为视频类型保存的命名筛选会继续显示为智能播放列表。</p>` },
    'playlists.manual': { name: '手动播放列表', content: `<p>手动播放列表是您自行创建的已保存播放队列。点击<b>添加新播放列表</b>创建，然后通过媒体卡片上的上下文菜单添加视频。</p><p>播放列表卡片显示前几个视频的缩略图。点击缩略图从第一个项目开始播放，点击名称可编辑列表、重命名或导出。播放器使用播放列表进行上一个/下一个导航。</p>` },
    markers: { name: '标记', content: `<p>标记是视频中保存的时刻。标记页汇总整个库中的标记，并以无限滚动的卡片显示。</p><p>在播放器中可创建收藏、书签（含章节），或关联<b>任意分类中的任意标签</b>。稍后可从此页或播放器标记面板返回。</p>` },
    player: { name: '视频播放器', content: `<p>内置播放器支持播放控制、播放列表、标记、缩略图、元数据编辑和删除操作。它用于在目录中处理视频，而不仅是观看。</p>` },
    'player.formats': { name: '支持的格式', content: `<p>播放器使用浏览器引擎直接播放兼容文件，例如 MP4（H.264 + AAC）和 WebM（VP8/VP9 + Opus）。</p><p>启用<strong>转码不支持的格式</strong>后，MKV、AVI、WMV、HEVC 等浏览器不兼容的格式会在观看时通过 FFmpeg 分片实时转码。通常几秒内即可开始播放。</p><p><strong>注意：</strong>实时转码会显著占用 CPU。如果直接播放失败且已启用转码，卡片悬停预览会尝试一次转换后的视频流。对于无法预览的格式，请打开内置播放器。</p><h3>推荐格式</h3><ul><li>H.264 视频和 AAC 音频的 MP4。</li><li>VP8/VP9 视频和 Opus 音频的 WebM。</li></ul>` },
    'player.hotkeys': { name: '播放器快捷键', content: playerHotkeys.cn },
    'player.marks_playlists': { name: '标记和播放列表', content: `<p>播放器可以显示当前播放列表和标记面板。标记可保存重要时刻——收藏、书签/章节，或绑定任意标签的标记——播放列表控制播放顺序。</p><p>当前帧可保存为缩略图，元数据值也可直接从播放器编辑。</p>` },
    sets: { name: '设置', content: `<p>设置分为：常规、外观、媒体库、文件、数据库、插件与关于。播放器与预览在“常规”。启用 Adult 插件后，抓取器设置会出现在“插件”。</p>` },
    'settings.general': { name: '常规', content: `<p>通用设置控制语言、浏览器/LAN 访问、默认筛选行为、观看计数、托盘行为、密码保护、内置视频播放器、视频卡片预览和可选本地 AI。首页显示的本地服务器地址可复制以供其他设备访问。</p><p>启用 LAN 访问以在同一网络的手机上打开目录；在浏览器中也可将 MediaChips 安装为 PWA（添加到主屏幕）。</p>` },
    'settings.general.app': { name: '应用与网络', content: `<p>在<b>设置 → 通用</b>中控制 LAN 访问、向其他设备显示的本地服务器 URL，并可安装 MediaChips 为 PWA。</p><p>另见<b>手机 LAN 访问</b>和<b>安装为应用 (PWA)</b>。</p>` },
    'settings.general.lan_phone': { name: '局域网手机访问', content: `<p>在<b>设置 → 通用</b>中启用<b>允许 LAN 访问</b>，以在同一网络的手机上打开目录。将首页或通用设置中的本地服务器 URL 复制到手机浏览器。</p><p>启用 LAN 访问后，首页显示手机提示：安装/添加到主屏幕。若已安装外壳看起来过时，请在手机上强制刷新页面（或清除站点数据/重新安装 PWA）。</p>` },
    'settings.general.pwa_install': { name: '安装为应用 (PWA)', content: `<p>在浏览器中（非桌面 Electron 应用），MediaChips 可注册为渐进式 Web 应用。浏览器提供时使用<b>安装应用</b>，或浏览器菜单 → 添加到主屏幕。</p><p>安装通常需要 HTTPS（或反向代理）。若更新后手机仍停留在旧 UI 外壳，请强制刷新或清除站点数据/重新安装 PWA。</p>` },
    'settings.general.locale': { name: '语言', content: `<p>在<b>设置 → 通用</b>中选择界面语言。更改适用于整个应用界面及存在翻译的内置帮助。</p>` },
    'settings.general.login': { name: '密码保护', content: `<p>可选的应用与浏览器界面密码锁。启用后，打开 MediaChips 需要在此设置的密码。</p>` },
    'settings.general.player': { name: '视频播放器', content: `<p>内置播放器选项位于 <b>设置 → 查看与播放</b>：系统播放器、独立窗口、恢复播放位置、转码及相关控件。</p><p>另见 <b>支持的格式</b> 和 <b>播放器快捷键</b>。</p>` },
    'settings.general.local_ai': { name: '本地 AI', content: `<p>本地 AI 是可选的设备端助手（Qwen2.5 1.5B，约 1 GB）。以界面语言回答，对操作类问题使用内置文档，从不调用云端 AI 服务。</p><h3>设置</h3><ol><li>打开<b>设置 → 媒体处理 → 本地 AI</b>。</li><li>开启<b>启用本地 AI</b>。</li><li>点击<b>下载模型</b>并等待状态就绪。</li></ol><p>加载模型约使用 2–3 GB RAM。</p><h3>使用位置</h3><ul><li><b>聊天</b> — 帮助菜单 → 本地 AI，或模型就绪后在设置中<b>打开聊天</b>。</li><li><b>筛选</b> — 输入目标并使用<b>AI 帮助</b>，然后应用建议的筛选行。</li><li><b>正则构建器</b> — 请求模式，然后应用或丢弃建议。</li><li><b>元数据辅助</b> — 显示本地 AI 面板处的可选帮助。</li></ul><p>若<b>AI 帮助</b>为灰色，模型尚未启用或下载。</p>` },
    'settings.appearance': { name: '外观', content: `<p>外观设置控制深色模式、主题颜色、卡片、页面布局（包括导航中的播放列表/标记和已保存筛选芯片）、<b>编辑对话框详细概览</b>切换、分页可见页数和 SFW 模式。页面级外观（如卡片大小和每页项目数）也可在媒体和标签页面的控制面板中更改。</p>` },
    'settings.appearance.theme': { name: '深色模式', content: `<p>在<b>设置 → 外观</b>中选择浅色、深色或跟随系统主题。系统跟随 OS 偏好。</p>` },
    'settings.appearance.colors': { name: '主题颜色', content: `<p>在<b>设置 → 外观</b>中设置界面的主要和次要强调色。</p>` },
    'settings.appearance.cards': { name: '卡片', content: `<p>卡片密度以及媒体和标签卡片上显示的字段。在<b>设置 → 外观</b>中配置默认值；每页卡片大小也可从控制面板更改。</p>` },
    'settings.appearance.page': { name: '页面布局', content: `<p><b>设置 → 外观</b>中的页面布局选项：</p><ul><li><b>已保存筛选集</b> — 在页面标题下显示快速应用芯片。</li><li><b>快速操作按钮</b> — 带应用栏操作的浮动按钮。</li><li><b>元数据字段图标</b>在编辑对话框中。</li><li><b>编辑对话框详细概览</b> — 概览是否默认展开。</li><li><b>合并标签字段</b> — 一个标签输入而非每分类一个字段。</li><li><b>筛选芯片中的图标</b>。</li><li><b>间距大小</b>（XS–XL）。</li><li><b>可见页数</b>在分页中（5–15）。</li></ul>` },
    'settings.appearance.editing_overview': { name: '编辑对话框概览', content: `<p>控制媒体/标签编辑对话框中的概览面板是否默认展开。折叠时显示简短摘要和填写进度；展开显示完整统计、日期和文件路径。</p><p>开关位于<b>设置 → 外观 → 页面布局</b>。从任何编辑对话框更改会更新所有编辑对话框的全局偏好。</p>` },
    'settings.appearance.sfw': { name: 'SFW 模式', content: `<p>SFW 模式隐藏或模糊敏感缩略图，以便在共享或公共环境中更安全地查看。位于<b>设置 → 常规</b>。</p>` },
    'settings.video': { name: '视频', content: `<p>播放器与卡片预览选项位于 <b>设置 → 常规</b>：系统播放器、独立窗口、恢复播放位置、静态缩略图、悬停播放、实时转码及相关选项。</p>` },
    'settings.library': { name: '媒体库', content: `<p>定义目录结构：自定义元数据字段、媒体类型、字段固定，以及从路径生成的快速标签。</p>` },
    'media.types': { name: '媒体类型', content: `<p>媒体类型按扩展名分组文件，并决定哪些元数据字段可用于对应媒体页面。视频是主要支持的类型。</p><p>打开媒体类型可更改固定字段和导航可见性。</p>` },
    'settings.files': { name: '文件', content: `<p>管理批量路径编辑与监听文件夹。Fingerprint 回填、查找丢失文件与生成预览工具在 <b>设置 → 来源与导入</b>。</p>` },
    'sets.tools.quick_tags': { name: '快速标签', content: `<p>快速标签会分析文件路径中的常见词，帮助更快创建标签值。导入带有有意义文件夹或文件名的库后很有用。</p>` },
    'settings.library.parse_tags': { name: '解析库标签', content: `<p><b>设置 → 媒体库与标签</b>下的工具，用于从整个库的文件和文件夹路径解析标签。在导入具有有意义路径名的媒体后很有用。</p>` },
    'sets.tools.bulk_paths': { name: '批量路径编辑', content: `<p>批量路径编辑按路径片段查找媒体记录，并在应用前预览替换结果。移动文件夹或更改磁盘路径后可使用。</p>` },
    'settings.files.folder_tags': { name: '文件夹标签', content: `<p>添加媒体时根据文件夹结构分配标签。在<b>设置 → 媒体库与标签</b>中配置。</p>` },
    'sets.tools.watched_folders': { name: '监听文件夹', content: `<p>监听文件夹会自动扫描配置的文件夹并添加新文件。大型文件夹扫描可能较慢，因此只配置真正需要监听的文件夹。</p><p>监视文件夹中的更改。将显示新增和丢失的文件。在性能较弱的处理器和较慢存储介质上处理大量文件时可能会很慢。</p><h3>监视文件夹与浏览文件夹有什么区别？</h3><p>监视文件夹用于检查新增和丢失的文件。“文件夹”页面和文件夹选择窗口是独立的：它们只能打开 MediaChips 可访问的位置。添加监视文件夹不会改变这些位置。</p><p>可浏览的位置取决于您的设备和配置。您可以在“文件夹”页面和文件夹选择窗口中查看当前列表。</p><p>在 Docker 中，这些是挂载到 <code>/media</code> 或在 <code>MEDIA_CHIPS_MEDIA_ROOTS</code> 中列出的文件夹。</p>` },
    'settings.files.content_hash': { name: '去重 fingerprint', content: `<p>请参阅 <b>数据库 → 去重 fingerprint</b>。混合 fingerprint 已取代原先分离的内容哈希与 oshash 工具。</p>` },
    'database.fingerprint': { name: '去重 fingerprint', content: `<p>回填用于重复检测的混合 fingerprint：视频与大文件用 oshash，较小的非视频媒体用 SHA-256。新文件通常在导入时获得；旧媒体请运行回填。也用于场景匹配与移动文件恢复。</p>` },
    'database.video_codec': { name: '视频编解码器回填', content: `<p>扫描视频以存储筛选和播放器决策使用的编解码器元数据。对缺少编解码器信息的旧媒体从<b>设置 → 插件</b>运行。</p>` },
    'settings.files.find_missing': { name: "恢复已移动文件的路径", content: `<p>扫描已连接驱动器上的文件夹，查找与数据库中路径失效的媒体匹配的文件。强匹配使用已存哈希/fingerprint；大小匹配仅在文件名也一致时显示。</p>` },
    'settings.files.generated_previews': { name: '生成的预览', content: `<p>为数据库中的视频生成或清除磁盘上的预览缩略图、网格与标记图像。生成作为后台任务运行。<b>设置 → 维护</b> 中还有图片缩略图生成与清理工具。</p>` },
    'settings.files.image_thumbs': { name: '图片缩略图', content: `<p>为图像媒体类型生成缩略图。从<b>设置 → 插件</b>作为后台任务运行生成。</p>` },
    'settings.files.detect_faces': { name: '人脸识别', content: `<p><b>设置 → 插件</b>下的人脸检测和匹配入口。完整设置和日常使用见<b>人脸识别</b>文章。</p>` },
    'settings.files.clear_generated': { name: '清除生成的图片', content: `<p>从磁盘删除生成的预览和缩略图以缩小备份。稍后可在 <b>设置 → 维护</b> 中重新生成。</p>` },
    'settings.database.library_reset': { name: '重置资料库', content: `<p>在<b>设置 → 维护</b>中，重置资料库可按类型（或全部）清空媒体，以及按分类（或全部标签和分类）清空标签。这不是回收站：默认进入回收站，可选择永久删除。从磁盘删除文件仅适用于媒体。媒体类型、其他字段、剩余分配和数据库设置会保留。</p>` },
    'sets.tools.video_preview': { name: '视频预览', content: `<p>视频预览包括静态缩略图、预览网格、时间线帧和悬停播放。生成会作为后台任务运行，完成后卡片会更新。</p><p>启用大预览后，在大预览上右键单击可将当前帧设为视频缩略图。</p><p>清除生成图片可减小备份大小，但之后需要重新生成预览。</p>` },
    'settings.plugins': { name: '插件', content: `<p>插件页列出已安装与内置插件，可启用/禁用，并可从 zip 或文件夹安装。商店版可能不含 Adult；请从 mediachips.app 下载 zip 并在此安装。</p><p>启用 Adult 插件后，其抓取器设置会出现在此页。</p>` },
    'settings.plugins.list': { name: '已安装插件', content: `<p>在<b>设置 → 插件</b>中启用或禁用已安装插件，并从 zip 或文件夹安装包。</p>` },
    data_scraper: { name: '数据抓取器', content: `<p>Adult 抓取器（表演者信息与场景匹配）由可选 Adult 插件提供，位于 <b>设置 → 插件</b>。填写 ThePornDB API 密钥、映射元数据字段，然后从表演者标签或视频开始抓取。</p><p><b>表演者：</b>创建“标签分类”类型字段，固定接收字段，配置映射，打开标签并点击 <b>抓取信息</b>。</p><p><b>场景：</b>视频需要 fingerprint（oshash）。使用查找场景/自动抓取按 fingerprint 或标题匹配，然后传输标签、海报与可选播放器标记。</p>` },
    database: { name: '数据库', content: `<p>管理本地数据库、备份、应用数据文件夹，以及维护工具：fingerprint 回填、视频编解码器回填、查找丢失文件、生成或清除预览。</p>` },
    'database.open_folder': { name: '打开数据文件夹', content: `<p>打开包含数据库和生成文件的应用数据目录。位于<b>设置 → 维护</b>。</p>` },
    'database.add': { name: '添加数据库', content: `<p>您可以创建多个数据库并在它们之间切换。适合分离媒体库，或在不影响主目录的情况下测试新结构。</p>` },
    'database.backups': { name: '管理备份', content: `<p>备份用于保护当前数据库状态。在大型导入、批量编辑、恢复或元数据结构实验前请创建备份。</p>` },
    'database.backups.create': { name: '创建备份', content: `<p>创建备份会保存数据库数据，并根据设置保存生成图片。如果需要较小的归档，可先删除生成预览。</p>` },
    'database.backups.restore': { name: '恢复备份', content: `<p>恢复会替换当前数据库。如果可能需要回到当前状态，请先创建备份。</p>` },
    'settings.about': { name: '关于和注册', content: `<p>关于标签页包含应用信息和注册状态。如果应用未注册，可能会有一些限制，例如每页显示的项目数量。</p>` },
  },
  ja: {
    app: { name: 'アプリケーション', content: `<p>MediaChips はローカルのメディアカタログです。データベースはローカルに保存され、ブラウザーインターフェースで操作できます。ホームページに表示されるローカルサーバーアドレスからメディアをストリーミングすることもできます。</p><p>このアプリは、メディアファイル、カスタムメタデータフィールド、タグ値、フィルター、プレイリスト、組み込み動画プレーヤーを中心に構成されています。</p>` },
    'app.first_launch': { name: '初回起動', content: `<p>初回設定のおすすめ手順：</p><ol><li><b>設定 → ライブラリ</b>を開き、必要なメタデータフィールドを作成します。</li><li>タグカテゴリを使う場合は、<b>タグカテゴリ</b>型のフィールドを少なくとも 1 つ作成します。</li><li>同じタブで<b>メディアタイプ</b>を開き、動画メディアタイプにフィールドをピン留めします。</li><li>メディアページを開き、ファイルまたはフォルダーを追加します。</li><li>フィルター、表示設定、保存したタブでライブラリを整理します。</li></ol>` },
    'app.core_concepts': { name: '基本概念', content: `<p><b>メディア</b>はライブラリ内のファイルです。<b>メディアタイプ</b>は、どの拡張子を同じグループに含めるかを定義します。</p><p><b>カスタムメタデータ</b>はデータモデルを定義します。<b>メタデータフィールド</b>は定義であり、<b>メタデータ値</b>は特定のメディアファイルまたはタグに入力する値です。</p><p><b>タグカテゴリ</b>型のフィールドはタグカテゴリを作成します。そのタグはメディアや他のタグに割り当てられます。</p>` },
    ui: { name: 'ユーザーインターフェース', content: `<p>インターフェースは、ナビゲーションメニュー、アプリバー、項目ページの固定<b>コントロールデッキ</b>、フィルターパネル、オプションのタブを中心に構成されています。デスクトップでは、メディアとタグのページは 3 パネルの<b>ブラウザーレイアウト</b>（サイドバー、グリッド、インスペクター）を使用します。ほとんどの操作はアプリバー、コントロールデッキ、項目のコンテキストメニューから利用できます。</p>` },
    'ui.menu': { name: 'メニュー', content: `<p>ナビゲーションメニューは、<b>ライブラリ</b>（ホーム、メディアタイプ、任意のプレイリストとマーカー）、<b>タグ</b>（タグカテゴリ。非表示のものはスポイラー内）、<b>システム</b>（設定）に分かれています。</p><p>メディアタイプのリンクはメディアページを開きます。タグカテゴリのリンクは、タグカテゴリ型フィールドのタグ値があるページを開きます。メニュー内のプレイリストとマーカーの表示は、<b>設定 → 外観</b>で制御します。</p>` },
    'ui.useToolbarStore': { name: 'ツールバー', content: `<p>アプリバーは現在のページに応じて変わります。メディアとタグのページでは<b>追加</b>、<b>選択</b>、<b>タブ</b>、<b>ランダム</b>操作が残ります。</p><p>項目ページの並べ替え、外観、フィルターはアプリバー下の固定<b>コントロールデッキ</b>にあります。外観パネルで現在のページのカードサイズ、間隔、表示モード、<b>ページあたりの項目数</b>（25、50、75、99 または ∞ で無限スクロール）を変更できます。</p>` },
    'ui.control_deck': { name: 'コントロールデッキ', content: `<p>すべてのメディアとタグの項目ページには、アプリバー下に固定<b>コントロールデッキ</b>があります。ページタイトル、項目数、並べ替え、グループ化、固定フィールドの編集、外観、フィルターを表示します。スクロール中も表示されたままです。</p><p>デスクトップでは並べ替えとグループ化が完全なフィールドで開きます。スマホではアイコンボタンに折りたたまれ 1 行に収まります。外観でカードサイズ、間隔、表示モード、ページあたりの項目数を変更。フィルターはデッキ内で展開します。</p>` },
    'ui.browser_layout': { name: 'ブラウザーレイアウト', content: `<p>デスクトップでは、メディアとタグのページは常に 3 パネルのブラウザーレイアウトを使用します：左サイドバー（ライブラリとタグ）、中央グリッド、右<b>インスペクター</b>。カードをクリックで確認、ダブルクリックで編集。クラシックレイアウト切替は削除されました。</p><p>パネルボタンでサイドバーとインスペクターを折りたたみ/展開。タグサイドバーは検索、カテゴリの展開/折りたたみ、検索クエリからのタグ作成に対応。</p>` },
    'ui.edit_dialogs': { name: '編集ダイアログ', content: `<p>メディアとタグの編集ダイアログはコンパクトなヘッダーと密度の高いコントロールを使用。左メディアパネルにサムネイルまたは動画プレビューとその下の編集操作。</p><p>概要ブロック（ファイルまたはタグ情報、日付、パス、入力進捗）は 1 行の概要に折りたため可能。<b>設定 → 外観 → 編集ダイアログの詳細概要</b>を使うか、概要ヘッダーから切り替え。関連オプション：同じ外観セクションのメタフィールドアイコンと混合タグ入力。</p>` },
    'ui.tabs': { name: 'タブ', content: `<p>タブでは、重要なメディア、タグ、フィルター済みページを開いたままにできます。ツールバーのタブボタンを使うと、現在のページ状態を保存して後で戻れます。</p>` },
    'ui.filters': { name: 'フィルター', content: `<p>フィルタードロワーでは、ファイルデータ、組み込みフィールド、ピン留めしたメタデータフィールド、タグ値の条件を組み合わせられます。フィルターは有効化、無効化、削除、保存、読み込みが可能です。タグ条件では、排他的な一致を要求する<b>only</b>モードを使用できます。</p><p>メディアページでは、重複ファインダーを使うと通常のフィルターを一時的に置き換え、重複の可能性があるファイルを表示します（ほとんどのメディアは fingerprint、画像はパスで判定）。</p>` },
    'ui.filters.local_ai': { name: 'フィルターの AI ヘルプ', content: `<p><b>AI ヘルプ</b>は短いリクエストを具体的なフィルター行に変換します。このコンピューター上で完結 — クラウド API なし。</p><h3>開始前</h3><ol><li><b>設定 → メディア処理 → ローカル AI</b>を開く。</li><li>ローカル AI を有効にし、モデルを 1 回ダウンロード（約 1 GB）。</li><li>ステータスがダウンロード済みまたは読み込み済みになるまで待つ。</li></ol><p>モデルが準備できるまで<b>AI ヘルプ</b>ボタンは非アクティブです。</p><h3>フィルターパネルで</h3><ol><li><b>完全</b>モードでフィルターを開く。</li><li>目標を入力、例：<code>rating &gt; 4</code>、<code>favorite</code>、<code>not watched month</code>、<code>1080p</code>、<code>Tags: name</code>。</li><li><b>AI ヘルプ</b>をクリック、提案フィルターを確認して<b>適用</b>。</li><li>フィルターパネルのメイン<b>適用</b>をクリックしてライブラリで実行。</li></ol><p>固定メタフィールドは名前で機能（<code>Girls: Lara</code>）。適用時にタグ名は ID に解決。未知のフィールドやタグはスキップ。設定詳細は<b>設定 → ローカル AI</b>。</p>` },
    'ui.selection': { name: '選択モード', content: `<p>選択モードは一括操作に使用します。複数のメディアファイルまたはタグを選択してから、アプリバーの操作でメタデータ値の編集、タグによる整理、その他の一括操作を行います。</p>` },
    media: { name: 'メディアライブラリ', content: `<p>メディアページには、選択したメディアタイプのファイルが表示されます。ページネーションまたは無限スクロール（1 ページあたりの項目数で ∞）、フィルター、並べ替え、カードのカスタマイズ、ドラッグ＆ドロップ追加、クイック操作に対応しています。</p>` },
    'media.adding': { name: 'メディアを追加', content: `<p>メディアページのアプリバーからメディアを追加します。Electron ではフォルダーを直接選択でき、ブラウザーではパスを貼り付けられます。</p><p>追加ダイアログは重複チェック、除外パス、ファイルパスからの任意のタグ解析に対応しています。追加はバックグラウンドタスクとして開始され、タスクリストで確認できます。</p><p>インポート完了後、結果ダイアログに <b>追加ファイルを整える</b> が表示されることがあります。パスタグ、プレビューグリッド、顔、CLIP、チャプター、タグ別整理、シーンスクレイプなどの任意ステップです。各チェックボックス横のヘルプアイコンを使います。</p>` },
    'media.adding.neighbor_tags': { name: '似たメディアからのタグ', content: `<p>ライブラリ内の視覚的に似た項目（visual hash / fingerprint の近傍）からタグを提案します。</p><p>高信頼の重複は自動適用でき、弱い提案は結果ダイアログで確認用に残ります。似た動画に既に良いタグがあるほど効果的です。</p>` },
    'media.adding.blind_faces': { name: '未知の顔のタグ', content: `<p>顔検出のあと、似た未ラベルの顔グループを新しい Person タグ（<code>Person 1</code>、<code>Person 2</code>…）にして動画へ適用できます。</p><p><b>設定 → メンテナンス → 顔認識</b> で人物カテゴリが必要です。あとでタグページで改名し、今後の照合で再利用したい場合は写真を追加してください。</p>` },
    'media.adding.chapters': { name: '自動チャプター', content: `<p>ffmpeg でシーンカット（利用可能な場合は無音/タイトルなどの手がかりも）を検出し、タイムラインのチャプターマークとして保存します。</p><p>再生成しない限り、既存の自動チャプターはスキップされます。手動ブックマークやタグ付きマークは削除されません。後から <b>設定 → メディア処理</b> でも実行できます。</p>` },
    'media.adding.organize': { name: 'タグフォルダーへ整理', content: `<p>直前に追加したファイルを、前回の <b>タグで整理</b> 構造（カテゴリ順と命名）に従って、選んだルート配下のフォルダーへ移動します。</p><p>ルートは慎重に確認してください。ディスク上でファイルが移動し、メディアパスが更新されます。選択モードのアプリバーから後で任意の選択を整理することもできます。</p>` },
    'media.parser': { name: 'パスタグパーサー', content: `<p>タグ解析が有効な場合、アプリはフォルダー名とファイル名をスペース、カンマ、アンダースコア、ダッシュ、ドット、丸括弧で分割し、語句をタグ名および同義語と比較します。</p><p>一致が見つかると、そのタグがメディアファイルに割り当てられます。同じカテゴリ内では、短い接頭辞より長いタグ名が優先されます。</p><p>任意のローカルニューラルパーサーは、パスから新しいタグを提案するためだけに使用され、既存のタグを自動で割り当てることはありません。</p><p>パーサーの設定は、タグカテゴリとして使用するメタデータフィールドの設定で行います。</p><p>インポート結果ダイアログの <b>パスから自動タグ付け</b> は、追加したばかりのファイルに同じパーサーを実行します。</p>` },
    'media.adding.visual_search': { name: 'ビジュアル検索インデックス', content: `<p>動画向けのローカル CLIP 埋め込みインデックスを作成し、<b>Find scene</b>、意味的に類似する検索、関連するビジュアルツールを使えるようにします。</p><p>インポート結果ダイアログの「整える」で <b>説明文でのシーン検索を準備する</b> を有効にします。CLIP モデルは確認後に一度だけ（約 150 MB）ダウンロードされ、このコンピュータに残ります。</p><p>後から <b>設定 → メンテナンス → CLIP セマンティック インデックス</b> でインデックスを埋めることもできます。インデックス作成はフレームからタグを作りません。</p>` },
    'media.face_recognition': { name: '顔認識', content: `<p>顔認識は動画内の顔を見つけ、人物タグを自動で付けられます。すべてローカルで動作。SCRFD 検出モデル（約 16 MB）と InsightFace R50 認識モデル（約 170 MB）は設定または初回検出/登録/マッチ時に、ダウンロードを確認した後にのみ 1 回ダウンロードされます。</p><h3>初回セットアップ</h3><ol><li><b>設定 → 処理とメンテナンス → 顔認識</b>を開く。</li><li><b>人物</b>タグカテゴリを選択 — 顔写真付きの人物を保存する任意のカテゴリ。認識したい各人にタグページの写真（_main または _avatar）が必要。</li><li><b>写真から顔を記憶</b>をクリックしてアプリに学習させる。</li><li><b>動画で顔を検出</b>をクリック。デフォルト設定では検出直後にマッチングが走り人物タグを適用。</li></ol><h3>日常使用</h3><p>セットアップ後は毎回フルウィザードは不要：</p><ul><li>動画を右クリック → <b>顔を検出</b>でその動画をスキャンし確認ダイアログを開く</li><li>またはインポート結果ダイアログのオプション</li><li>または設定からライブラリスキャンを再実行</li></ul><p>ライブラリスキャンはマッチング用の顔埋め込みを保存し、クロップギャラリーではありません。クロッププレビューは確認中の動画のみ生成。</p><p>写真付きの新しい人物を追加したら、再度<b>写真から顔を記憶</b>（または顔ライブラリを再構築）してから検出/マッチ。</p><h3>ヒント</h3><ul><li>最も簡単なワークフローでは<b>顔検出直後にマッチ</b>と<b>タグを自動適用</b>をオンに。</li><li>誤マッチが出たら詳細設定で信頼度を上げるか<b>提案のみ</b>を使用。</li><li>ステップ 5（手動マッチ）は自動マッチオフ時または既存の顔を再マッチしたい場合のみ必要。</li></ul>` },
    'media.view': { name: '表示と並べ替え', content: `<p>並べ替えで名前、ファイルパス、日付、評価、組み込みフィールド、固定メタデータフィールド順にメディアを並べます。並べ替え、グループ化、外観、フィルターはアプリバー下の固定<b>コントロールデッキ</b>にあり、スマホでは並べ替えとグループ化がアイコンボタンに折りたたまれます。</p><p>外観パネルでカードサイズ、間隔、表示モード、ページあたりの項目数を制御。動画ページは設定に応じてカード、行、ワイド画像、メイソンリー表示が可能。</p>` },
    'media.file_paths': { name: 'ファイルパス', content: `<p>各メディアファイルには、パス、拡張子、ファイル名、生成されたプレビューデータが保存されます。ディスク上でファイルを移動した場合は、ライブラリを再インポートせず、ファイルパス編集ツールを使用してください。</p><p>一括パス編集ツールでは、パスの一部を検索し、多数のメディアレコード内で一度に置換できます。</p>` },
    tags: { name: 'タグ', content: `<p>タグはタグカテゴリ型のメタデータフィールド内の値です。タグはメディアファイルや他のタグに割り当てられるため、出演者 → 国、映画 → 俳優のような関係を構築できます。</p>` },
    'tags.categories': { name: 'タグカテゴリ', content: `<p>タグカテゴリは、タグカテゴリ型のメタデータフィールドによって作成されます。カテゴリ設定では、ナビゲーションでの表示、評価やお気に入りなどの組み込みフィールドの有無、タグページにピン留めする子フィールドを制御します。</p><p><b>Marks in player</b> の個別オプションは不要です。どのカテゴリのどのタグでもプレーヤーのマークに使えます。</p>` },
    'tags.tag_page': { name: 'タグページ', content: `<p>タグページには、1 つのタグ値とそれに関連付けられたメディアが表示されます。子メタデータフィールドをピン留めすると、タグ自身に画像、色、評価、メモ、その他の値を持たせることもできます。</p>` },
    'tags.session_focus': { name: 'セッションフォーカス', content: `<p><b>セッションフォーカス</b>は、現在のブラウザセッションで 1 つのタグを固定し、同じタグを何度も探さずにメディアへ素早く付けられるようにします。フォーカス中はアプリバーの下にスティッキーなフォーカスバーが表示されます。</p><h3>フォーカスの開始</h3><ul><li>タグカードを右クリック → <b>Focus session</b></li><li>タグページのツールバーまたはコンテキストメニューからフォーカス</li><li>メディアカード上の固定タグチップを右クリック → <b>Focus session</b></li></ul><p>同じメニューの <b>Clear focus</b>、またはフォーカスバーの閉じるボタンで解除します。</p><h3>フォーカスバー</h3><ul><li>タグチップをクリックするとそのタグページを開きます</li><li><b>Tagged media</b> はフォーカスタグ付きのメディアを開きます</li><li><b>Find more to tag</b> はフォーカスタグが<i>まだない</i>メディアを開きます</li></ul><h3>フォーカスタグの適用</h3><p>フォーカス中は、メディアのコンテキストメニューと選択アクションに <b>Add focus tag</b> が表示されます。1 枚または複数選択に素早く付けられます。</p><p>フォーカスは現在のセッションのみです。ウィンドウを閉じるかクリアすると消えます。</p>` },
    meta: { name: 'カスタムメタデータ', content: `<p>カスタムメタデータはアプリのデータモデルです。保存したい情報に応じて、テキスト、数値、日付、評価、チェックボックス、選択可能なタグ値のフィールドを作成します。</p><p>フィールドは定義です。値は後からメディアカード、編集ダイアログ、タグページで入力します。</p>` },
    'meta.assign': { name: 'メタデータフィールドをピン留め', content: `<p>メタデータフィールドのピン留め（関連付け）は、フィールド定義をどこで値入力に利用できるかを決めます。</p><p>ピン留めを管理する主な場所は<b>設定 → ライブラリとタグ → メディアとタグのフィールド</b>です。<b>メディアタイプ</b>と<b>タグカテゴリ</b>を切り替え、リストから項目を選び、フィールドをドラッグしてピン留めまたは解除します。</p><h3>メディアタイプにピン留め</h3><p>たとえば動画のように、フィールドを 1 つ以上のメディアタイプに関連付けます。ピン留め後、そのフィールドはメディアカード、メディア編集ダイアログ、フィルター、並べ替えに表示されます。</p><p>メタデータフィールド編集ダイアログの<b>ピン留め済み</b>、またはメディアタイプ編集時の<b>設定 → ライブラリとタグ → メディアタイプ</b>で設定します。</p><h3>タグカテゴリにピン留め</h3><p><b>タグカテゴリ</b>型のフィールドだけが、子フィールドをそのタグカテゴリにピン留めできます。たとえば、国や誕生日の子フィールドを出演者カテゴリにピン留めすると、各出演者タグページとタグ編集ダイアログに表示されます。</p><p>タグカテゴリフィールドを開いて編集し、<b>ピン留め済み</b>セクションの<b>子フィールド</b>タブを使うか、<b>設定 → ライブラリとタグ → メディアとタグのフィールド</b>の<b>タグカテゴリ</b>ビューを使用します。</p><p><b>重要：</b>メディアタイプまたはタグカテゴリからピン留めを外すと、影響を受けるメディアファイルまたはタグに保存された、そのフィールドのすべての値も削除されます。</p>` },
    meta_types: { name: 'フィールドタイプ', content: `<p>フィールドタイプは、値の編集、表示、フィルター、並べ替え方法を制御します。必要なデータに合う最もシンプルなタイプを選択してください。</p>` },
    'meta_types.tags': { name: 'タグカテゴリ', content: `<p>ここでタグカテゴリを作成、設定します。このカテゴリのページがナビゲーションメニューに表示されます。そのページでタグ自体を追加してください。ジャンル、人物、国、スタジオ、色など、再利用する分類に適しています。</p><p>このカテゴリのタグは、特別な marks オプションなしでプレーヤーのマークに紐付けできます。</p>` },
    'meta_types.string': { name: 'テキスト', content: `<p>テキストフィールドには、説明、メモ、自由形式の値を保存します。エディタは1行から始まり、テキストに合わせて高くなります（ブックマークと同じ）。値をタグとして再利用しない場合に便利です。</p>` },
    'meta_types.number': { name: '数値', content: `<p>数値フィールドには、件数、サイズ、スコア、その他の数値データを保存します。フィルターと並べ替えに使用できます。</p>` },
    'meta_types.boolean': { name: 'チェックボックス', content: `<p>チェックボックスフィールドには、はい/いいえの値を保存します。お気に入りやブックマークとは独立したフラグに使用します。</p>` },
    'meta_types.rating': { name: '評価', content: `<p>評価は、星または他のアイコンで表示される数値フィールドです。最大値、色、アイコン、半分刻みをフィールド設定で構成します。</p>` },
    'meta_types.date': { name: '日付', content: `<p>日付フィールドには、公開日、誕生日、最終視聴日、アーカイブ日などを保存します。日付フィルターにも適しています。</p>` },
    playlists: { name: 'プレイリスト', content: `<p>MediaChips は、プレイリストページで 2 種類のプレイリストに対応しています：</p><ul><li><b>スマートプレイリスト</b>は保存済みフィルタールールに従い、ライブラリの変更時に自動更新されます。</li><li><b>マイプレイリスト</b>は、自分で選んで手動で並べ替えた固定の動画リストを保存します。</li></ul>` },
    'playlists.smart': { name: 'スマートプレイリスト', content: `<p>スマートプレイリストは、保存済みのフィルター条件に基づく動的な再生キューです。固定リストではなく、保存したフィルターに一致するすべての動画が含まれます。メディアの追加、編集、削除に応じて件数も更新されます。</p><h3>スマートプレイリストの作成方法</h3><ol><li><b>動画</b>メディアページを開きます。</li><li>フィルタードロワーを開き、タグ、評価、お気に入り、ファイルデータ、ピン留めしたメタデータフィールドなど、必要な条件を追加します。</li><li>フィルターを適用し、結果が正しいことを確認します。</li><li>フィルタードロワーの<b>保存</b>をクリックし、名前を入力して確定します。</li><li>保存済みフィルターが、プレイリストページの<b>スマートプレイリスト</b>に表示されます。</li></ol><h3>再生</h3><p>スマートプレイリストのカードまたはリスト行の再生ボタンをクリックします。最初に一致した動画から再生が始まり、完全なフィルター済みキューがプレーヤーに読み込まれます。前後の移動にはプレーヤーのプレイリストパネルを使用します。</p><h3>条件の更新</h3><p>含める動画を変更するには、動画メディアページを開き、フィルターチップから保存済みフィルターを読み込み、条件を調整して再度保存します。同名で動画メディアタイプに保存したフィルターは、引き続きスマートプレイリストとして表示されます。</p>` },
    'playlists.manual': { name: '手動プレイリスト', content: `<p>手動プレイリストは、自分で作成する保存済み再生キューです。<b>新しいプレイリストを追加</b>で作成してから、メディアカードのコンテキストメニューで動画を追加します。</p><p>プレイリストカードには、先頭の動画のサムネイルが表示されます。サムネイルをクリックすると最初の項目から再生し、プレイリスト名をクリックするとリストの編集、名前変更、エクスポートができます。プレーヤーは前後の移動にこのプレイリストを使用します。</p>` },
    markers: { name: 'マーカー', content: `<p>マーカーは動画から保存した時点です。マーカーページでは、ライブラリ全体のマーカーを集め、無限スクロールのカードとして表示します。</p><p>プレーヤーではお気に入り、ブックマーク（チャプターを含む）、または<b>任意のカテゴリの任意のタグ</b>を付けられます。このページまたはプレーヤーのマークパネルから後で戻れます。</p>` },
    player: { name: '動画プレーヤー', content: `<p>組み込みプレーヤーは、再生コントロール、プレイリスト、マーク、サムネイル、メタデータ編集、削除操作に対応しています。単に動画を見るだけでなく、カタログ内の動画ファイルを扱うために最適化されています。</p>` },
    'player.formats': { name: '対応フォーマット', content: `<p>プレーヤーはブラウザーエンジンを使用して、MP4（H.264 + AAC）や WebM（VP8/VP9 + Opus）などの互換ファイルを直接再生します。</p><p><strong>未対応フォーマットをトランスコード</strong>を有効にすると、MKV、AVI、WMV、HEVC、その他ブラウザー非対応のフォーマットを、視聴中に FFmpeg で短いチャンクへオンザフライ変換します。通常、再生は数秒以内に始まります。</p><p><strong>重要：</strong>ライブトランスコードは大量の CPU を使用します。直接再生に失敗し、トランスコードが有効な場合、カードのホバー時プレビューは変換されたストリームを一度試します。プレビューできない形式は組み込みプレーヤーで開いてください。</p><h3>推奨される直接再生フォーマット</h3><ul><li>H.264 動画と AAC 音声の MP4。</li><li>VP8/VP9 動画と Opus 音声の WebM。</li></ul>` },
    'player.hotkeys': { name: 'プレーヤーのショートカットキー', content: playerHotkeys.ja },
    'player.marks_playlists': { name: 'マークとプレイリスト', content: `<p>プレーヤーには現在のプレイリストとマークパネルを表示できます。重要場面の保存にはマーク（お気に入り、ブックマーク/チャプター、任意タグ付き）を、再生順序の制御にはプレイリストを使います。</p><p>現在のフレームをサムネイルとして保存でき、プレーヤーを離れずにメタデータ値を編集することもできます。</p>` },
    sets: { name: '設定', content: `<p>設定は、一般、外観、ライブラリ、ファイル、データベース、プラグイン、情報のタブに分かれています。動画プレーヤーとプレビューの設定は一般にあります。Adult プラグインが有効な場合、Adult スクレイパーはプラグインに表示されます。</p>` },
    'settings.general': { name: '一般', content: `<p>一般設定は言語、ブラウザ/LAN アクセス、デフォルトフィルター動作、視聴カウント、トレイ動作、パスワード保護、組み込み動画プレーヤー、動画カードプレビュー、オプションのローカル AI を制御。ホームページのローカルサーバーアドレスは他デバイスからのアクセス用にコピー可能。</p><p>LAN アクセスを有効にすると同一ネットワークのスマホからカタログを開けます。ブラウザでは MediaChips を PWA としてインストール（ホーム画面に追加）も可能。</p>` },
    'settings.general.app': { name: 'アプリとネットワーク', content: `<p><b>設定 → 一般</b>で LAN アクセス、他デバイス向けローカルサーバー URL、MediaChips の PWA インストールを制御。</p><p><b>スマホ LAN アクセス</b>と<b>アプリとしてインストール (PWA)</b>も参照。</p>` },
    'settings.general.lan_phone': { name: 'LAN からのスマホアクセス', content: `<p><b>設定 → 一般</b>で<b>LAN アクセスを許可</b>を有効にすると、同一ネットワークのスマホからカタログを開けます。ホームページまたは一般設定のローカルサーバー URL をスマホブラウザにコピー。</p><p>LAN アクセスオン時、ホームページにスマホ向けヒント：インストール/ホーム画面に追加。インストール済みシェルが古い場合はスマホで強制再読み込み（またはサイトデータ削除/PWA 再インストール）。</p>` },
    'settings.general.pwa_install': { name: 'アプリとしてインストール (PWA)', content: `<p>ブラウザ（デスクトップ Electron アプリ以外）では MediaChips を Progressive Web App として登録可能。ブラウザが提案したら<b>アプリをインストール</b>、またはブラウザメニュー → ホーム画面に追加。</p><p>インストールには通常 HTTPS（またはリバースプロキシ）が必要。更新後にスマホが古い UI シェルに留まる場合は強制再読み込みまたはサイトデータ削除/PWA 再インストール。</p>` },
    'settings.general.locale': { name: '言語', content: `<p><b>設定 → 一般</b>でインターフェース言語を選択。変更はアプリ UI 全体と翻訳がある組み込みヘルプに適用。</p>` },
    'settings.general.login': { name: 'パスワード保護', content: `<p>アプリとブラウザ UI の任意のパスワードロック。有効にすると、MediaChips を開くときにここで設定したパスワードが必要です。</p>` },
    'settings.general.player': { name: 'ビデオプレーヤー', content: `<p>内蔵プレーヤーのオプションは <b>設定 → 表示と再生</b> にあります：システムプレーヤー、別ウィンドウ、再生位置の復元、トランスコード関連の設定。</p><p><b>対応フォーマット</b> と <b>プレーヤーのホットキー</b> も参照してください。</p>` },
    'settings.general.local_ai': { name: 'ローカル AI', content: `<p>ローカル AI はオプションのデバイス上アシスタント（Qwen2.5 1.5B、約 1 GB）。インターフェース言語で回答し、操作質問には組み込みドキュメントを使用、クラウド AI サービスは呼び出しません。</p><h3>セットアップ</h3><ol><li><b>設定 → 処理とメンテナンス → ローカル AI</b>を開く。</li><li><b>ローカル AI を有効にする</b>をオン。</li><li><b>モデルをダウンロード</b>をクリックし、ステータスが準備完了になるまで待つ。</li></ol><p>モデル読み込みは約 2–3 GB の RAM を使用。</p><h3>使用場所</h3><ul><li><b>チャット</b> — ヘルプメニュー → ローカル AI、またはモデル準備後設定の<b>チャットを開く</b>。</li><li><b>フィルター</b> — 目標を入力して<b>AI ヘルプ</b>、提案行を適用。</li><li><b>正規表現ビルダー</b> — パターンを依頼し、提案を適用または破棄。</li><li><b>メタデータ支援</b> — ローカル AI パネル表示時のオプションヘルプ。</li></ul><p><b>AI ヘルプ</b>がグレーアウトなら、モデルが未有効または未ダウンロード。</p>` },
    'settings.appearance': { name: '外観', content: `<p>外観設定はダークモード、テーマ色、カード、ページレイアウト（ナビのプレイリスト/マーカーと保存フィルターチップ含む）、<b>編集ダイアログの詳細概要</b>切替、ページネーション表示ページ数、SFW モードを制御。カードサイズやページあたり項目数などページ単位の外観もメディア/タグページのコントロールデッキから変更可能。</p>` },
    'settings.appearance.theme': { name: 'ダークモード', content: `<p><b>設定 → 外観</b>でライト、ダーク、システムテーマを選択。システムは OS 設定に従います。</p>` },
    'settings.appearance.colors': { name: 'テーマカラー', content: `<p><b>設定 → 外観</b>でインターフェースのプライマリとセカンダリのアクセント色を設定。</p>` },
    'settings.appearance.cards': { name: 'カード', content: `<p>カード密度とメディア/タグカードに表示するフィールド。<b>設定 → 外観</b>でデフォルトを設定；ページごとのカードサイズはコントロールデッキからも変更可能。</p>` },
    'settings.appearance.page': { name: 'ページレイアウト', content: `<p><b>設定 → 外観</b>のページレイアウトオプション：</p><ul><li><b>保存済みフィルターセット</b> — ページ見出し下にクイック適用チップ。</li><li><b>クイックアクションボタン</b> — アプリバーの操作付きフローティングボタン。</li><li><b>メタデータフィールドアイコン</b>を編集ダイアログで。</li><li><b>編集ダイアログの詳細概要</b> — 概要を展開した状態で開始するか。</li><li><b>統合タグフィールド</b> — カテゴリごとのフィールドの代わりに 1 つのタグ入力。</li><li><b>フィルターチップのアイコン</b>。</li><li><b>間隔サイズ</b>（XS–XL）。</li><li><b>表示ページ数</b>（5–15）。</li></ul>` },
    'settings.appearance.editing_overview': { name: '編集ダイアログの概要', content: `<p>メディア/タグ編集ダイアログの概要パネルが展開状態で開始するか制御。折りたたみ時は短い概要と入力進捗；展開で完全な統計、日付、ファイルパス。</p><p>切替は<b>設定 → 外観 → ページレイアウト</b>。編集ダイアログから変更するとすべての編集ダイアログのグローバル設定が更新。</p>` },
    'settings.appearance.sfw': { name: 'SFW モード', content: `<p>SFW モードは共有または公共環境でより安全に見るため、センシティブなサムネイルを非表示またはぼかします。<b>設定 → 一般</b>にあります。</p>` },
    'settings.video': { name: '動画', content: `<p>プレーヤーとカードプレビューの設定は、<b>設定 → 一般</b>にあります。システムプレーヤー、別ウィンドウ、再生位置の復元、静的サムネイル、ホバー再生、ライブトランスコード、関連オプションを設定できます。</p>` },
    'settings.library': { name: 'ライブラリ', content: `<p>ライブラリ設定では、カスタムメタデータフィールド、メディアタイプ、フィールドのピン留め、パスからのクイックタグなど、カタログの構造を定義します。</p>` },
    'media.types': { name: 'メディアタイプ', content: `<p>メディアタイプは拡張子ごとにファイルをグループ化し、そのメディアページで利用できるメタデータフィールドを決定します。動画タイプが主な対応タイプです。</p><p>メディアタイプを開くと、ピン留めしたメタデータフィールドとナビゲーションでの表示を変更できます。</p>` },
    'settings.files': { name: 'ファイル', content: `<p>ファイル設定では、一括パス編集と監視フォルダーを管理します。fingerprint の補完、欠落ファイルの復元、生成プレビューツールは<b>設定 → ソースとインポート</b>にあります。</p>` },
    'sets.tools.quick_tags': { name: 'クイックタグ', content: `<p>クイックタグはファイルパスから共通の単語を分析し、タグ値の作成を迅速にします。意味のあるフォルダー名やファイル名を持つライブラリをインポートした後に便利です。</p>` },
    'settings.library.parse_tags': { name: 'ライブラリタグの解析', content: `<p><b>設定 → ライブラリとタグ</b>のツールで、ライブラリ全体のファイルとフォルダパスからタグを解析。意味のあるパス名のメディアをインポートした後に有用。</p>` },
    'sets.tools.bulk_paths': { name: '一括パス編集', content: `<p>一括パス編集では、パスの断片でメディアレコードを検索し、適用前に置換内容をプレビューします。フォルダーを移動した後やドライブパスを変更した後に使用してください。</p>` },
    'settings.files.folder_tags': { name: 'フォルダタグ', content: `<p>メディア追加時にフォルダ構造に基づいてタグを割り当て。<b>設定 → ライブラリとタグ</b>で設定。</p>` },
    'sets.tools.watched_folders': { name: '監視フォルダー', content: `<p>監視フォルダーは設定したフォルダーを自動的にスキャンして、新しいファイルを追加します。大きなフォルダーではスキャンに時間がかかることがあるため、実際に監視したいフォルダーだけを設定してください。</p><p>フォルダー内の変更を監視します。新しいファイルと失われたファイルが表示されます。プロセッサーが弱く、ファイルが多数含まれる低速ストレージ メディアでは動作が遅くなる可能性があります。</p><h3>監視フォルダーとフォルダー参照の違いは？</h3><p>監視フォルダーでは、新しいファイルと失われたファイルを確認します。フォルダーページとフォルダー選択は別の機能で、MediaChips がアクセスできる場所だけを開きます。監視フォルダーを追加しても、その場所は変わりません。</p><p>参照できる場所は、デバイスと設定によって異なります。現在の一覧は、フォルダーページとフォルダー選択画面で確認できます。</p><p>Docker では、<code>/media</code> にマウントしたフォルダー、または <code>MEDIA_CHIPS_MEDIA_ROOTS</code> で指定したフォルダーです。</p>` },
    'settings.files.content_hash': { name: '重複検出 fingerprint', content: `<p><b>データベース → 重複検出 fingerprint</b>を参照してください。ハイブリッド fingerprint は、以前の別々のコンテンツハッシュおよび oshash ツールに置き換わりました。</p>` },
    'database.fingerprint': { name: '重複検出 fingerprint', content: `<p>fingerprint の補完は、重複検出用のハイブリッド fingerprint を追加します。動画と大きなファイルには oshash、小さな非動画メディアには SHA-256 を使用します。新しいファイルには通常インポート時に fingerprint が付加されます。古いメディアには補完を実行してください。fingerprint はシーン照合や移動したファイルの復元にも使われます。</p>` },
    'database.video_codec': { name: 'ビデオコーデックのバックフィル', content: `<p>動画をスキャンしてフィルターとプレーヤー判断に使うコーデックメタデータを保存。コーデック情報のない旧メディアは<b>設定 → ライブラリとタグ</b>から実行。</p>` },
    'settings.files.find_missing': { name: "移動したファイルのパスを復元", content: `<p>接続済みドライブ上のフォルダーをスキャンし、データベース内でパスが壊れているメディアと一致するファイルを探します。強い一致には保存済みのハッシュ/fingerprint を使い、サイズの一致はファイル名も一致する場合にのみ使用されます。</p>` },
    'settings.files.generated_previews': { name: '生成済みプレビュー', content: `<p>データベース内の動画について、ディスクに保存されたプレビューサムネイル、グリッド、マーカー画像を生成または削除します。生成はバックグラウンドタスクとして実行されます。画像サムネイルの生成および削除ツールも <b>設定 → メンテナンス</b> にあります。</p>` },
    'settings.files.image_thumbs': { name: '画像サムネイル', content: `<p>画像メディアタイプのサムネイルを生成。<b>設定 → ライブラリとタグ</b>からバックグラウンドタスクで実行。</p>` },
    'settings.files.detect_faces': { name: '顔認識', content: `<p><b>設定 → ライブラリとタグ</b>の顔検出とマッチングの入口。セットアップと日常使用は<b>顔認識</b>記事を参照。</p>` },
    'settings.files.clear_generated': { name: '生成画像を消去', content: `<p>生成されたプレビューとサムネイルをディスクから削除してバックアップを縮小。後で <b>設定 → メンテナンス</b> から再生成可能。</p>` },
    'settings.database.library_reset': { name: 'ライブラリをリセット', content: `<p><b>設定 → メンテナンス</b>のライブラリリセットは、タイプ別（またはすべて）のメディアと、カテゴリ別（またはすべてのタグとカテゴリ）のタグを空にします。ゴミ箱ではありません。既定ではゴミ箱へ入り、完全削除も選べます。ファイル削除はメディアのみ。メディアタイプ、他のフィールド、残りの割り当て、データベース設定は残ります。</p>` },
    'sets.tools.video_preview': { name: '動画プレビュー', content: `<p>動画プレビューには、静的サムネイル、プレビューグリッド、グリッドスプライトからのホバータイムラインフレーム、ホバー再生があります。生成はバックグラウンドタスクとして実行され、プレビューの準備ができるとカードが更新されます。</p><p>大きなプレビューを有効にした場合は、拡大プレビューを右クリックすると現在のフレームを動画サムネイルに設定できます。</p><p>生成済み画像を削除するとバックアップサイズを減らせますが、プレビューは再度生成する必要があります。</p>` },
    'settings.plugins': { name: 'プラグイン', content: `<p>プラグインタブには、インストール済みおよび同梱のプラグインが一覧表示され、有効化または無効化、zip またはフォルダーからのパックのインストールができます。ストア版には Adult が含まれていない場合があります。mediachips.app から Adult zip をダウンロードして、ここでインストールしてください。</p><p>Adult プラグインを有効にすると、そのスクレイパー設定がこのタブに表示されます。</p>` },
    'settings.plugins.list': { name: 'インストール済みプラグイン', content: `<p><b>設定 → プラグイン</b>でインストール済みプラグインの有効/無効と zip またはフォルダからのパックインストール。</p>` },
    data_scraper: { name: 'データスクレイパー', content: `<p>Adult スクレイパー（出演者情報とシーン照合）は、<b>設定 → ライブラリとタグ</b>にある任意の Adult プラグインで提供されます。ThePornDB API キーを入力し、メタデータフィールドをマッピングしてから、出演者タグまたは動画からスクレイピングします。</p><p><b>出演者：</b>タグカテゴリフィールドを作成し、スクレイパー値の受け取り先となるフィールドをピン留めしてマッピングを設定します。出演者タグを開き、<b>情報をスクレイピング</b>をクリックします。</p><p><b>シーン：</b>動画には fingerprint（oshash）が必要です。動画または一括操作からシーンの検索/自動スクレイピングを使用し、fingerprint またはタイトルで照合して、タグ、ポスター、任意のプレーヤーマーカーを転送します。</p>` },
    database: { name: 'データベース', content: `<p>データベース設定では、ローカルデータベース、バックアップ、アプリケーションデータフォルダー、fingerprint の補完、動画コーデックの補完、欠落ファイルの検索、プレビュー画像の生成または削除などのメンテナンスツールを管理します。</p>` },
    'database.open_folder': { name: 'データフォルダを開く', content: `<p>データベースと生成ファイルを含むアプリデータディレクトリを開く。<b>設定 → メンテナンス</b>で利用可能。</p>` },
    'database.add': { name: 'データベースを追加', content: `<p>複数のデータベースを作成し、切り替えることができます。ライブラリを分けたり、メインカタログを変更せずに新しい構造を試したりする場合に便利です。</p>` },
    'database.backups': { name: 'バックアップを管理', content: `<p>バックアップは現在のデータベース状態を保護します。大規模なインポート、一括編集、復元、メタデータ構造の実験を行う前にバックアップを作成してください。</p>` },
    'database.backups.create': { name: 'バックアップを作成', content: `<p>バックアップを作成すると、データベースデータと、設定に応じて生成済み画像が保存されます。より小さなアーカイブが必要な場合は、先に生成済みプレビューを削除してください。</p>` },
    'database.backups.restore': { name: 'バックアップを復元', content: `<p>復元すると現在のデータベースが置き換えられます。現在の状態に戻る必要がある場合は、先にバックアップを作成してください。</p>` },
    'settings.about': { name: '情報と登録', content: `<p>情報タブには、アプリ情報と登録状態があります。アプリが未登録の場合、1 ページあたりに表示できる項目数など、一部の制限が適用されることがあります。</p>` },
  },
}


// Settings article IDs remain stable after navigation reorganization.
const settingsDocumentationUpdates: Record<string, Record<string, {name: string; content: string}>> = {
  "en": {
    "sets": {
      "name": "Settings",
      "content": "<p>General · Appearance · Viewing · Library & tags · Media processing · Maintenance · Files, paths & duplicates · Sources & import · Data & backups · Plugins · About.</p><p>Search settings.</p><p>Existing tab and section links remain valid. Use the search above the settings menu to jump to a section. Quick tags and field pinning no longer require an Advanced switch.</p>"
    },
    "settings.general": {
      "name": "General",
      "content": "<p>Language, app behavior, access and security.</p>"
    },
    "settings.appearance": {
      "name": "Appearance",
      "content": "<p>Theme, colors, zoom, navigation, cards, filters, editing controls, spacing and pagination. Slideshow preferences are under Viewing; SFW mode is under General → Access & security.</p>"
    },
    "settings.viewing": {
      "name": "Viewing",
      "content": "<p>Video player, previews and slideshows.</p>"
    },
    "settings.video": {
      "name": "Viewing",
      "content": "<p>Video player, previews and slideshows.</p>"
    },
    "settings.library": {
      "name": "Library & tags",
      "content": "<p>Metadata fields, media types and tagging.</p>"
    },
    "settings.files": {
      "name": "Sources & import",
      "content": "<p>Watched folders, cloud accounts, NAS and import.</p>"
    },
    "settings.maintenance": {
      "name": "Maintenance",
      "content": "<p>Library health, media details and cleanup.</p>"
    },
    "database": {
      "name": "Data & backups",
      "content": "<p>Libraries, backups and history.</p>"
    },
    "settings.plugins": {
      "name": "Plugins",
      "content": "<p>Install and manage extensions.</p>"
    },
    "settings.about": {
      "name": "About",
      "content": "<p>License and application information.</p>"
    },
    "settings.search": {
      "name": "Search settings",
      "content": "<p>Search by the name or description of a setting. Results include dependent controls even when their section is not open. Select a result or press Enter to open the section. Escape clears the search. Only available plugin panels appear in results.</p>"
    },
    "settings.security": {
      "name": "Access and security",
      "content": "<p>General → Access & security contains LAN/browser access, password protection, password hints, idle auto-lock and SFW mode.</p>"
    },
    "settings.navigation": {
      "name": "Navigation",
      "content": "<p>Configure the navigation bar position and visibility of playlists, markers and trash under Appearance → Navigation.</p>"
    },
    "settings.slideshow": {
      "name": "Image slideshow",
      "content": "<p>Viewing contains the slideshow interval and loop option. Virtual rendering is enabled automatically for supported card grids.</p>"
    },
    "settings.tag_categories": {
      "name": "Tag categories",
      "content": "<p>Create and manage tag categories in Library & tags. Select the default category here as well.</p>"
    },
    "settings.chip_recipes": {
      "name": "Chip recipes",
      "content": "<p>Import, preview and export reusable catalog structures in Library & tags.</p>"
    },
    "settings.sources.accounts": {
      "name": "Cloud and NAS",
      "content": "<p>Sources & import combines watched folders, cloud accounts, NAS browsing and import options. Import plugins appear here when enabled.</p><p>Google Drive, OneDrive and Dropbox need your own OAuth client from each provider. Sign-in runs on the MediaChips server. On the same computer the consent page closes by itself. From another device (NAS, Docker) the provider redirects to a page that does not open: copy the full address from the address bar and paste it into the field in the account dialog. The link is valid for 10 minutes.</p><p>Extra Google Drive accounts can reuse the main Google Drive client.</p>"
    },
    "settings.metadata_transfer": {
      "name": "Metadata transfer",
      "content": "<p>Use Sources & import → Metadata transfer to export or import metadata. Review the transfer dialog before applying changes.</p>"
    },
    "settings.duplicates": {
      "name": "Duplicates and copies",
      "content": "<p>Open Files, paths & duplicates. Choose the media type and comparison method, then open the review. Similarity, verification and automatic copy discovery are on the same page. Review the primary file and file actions before merging.</p>"
    },
    "settings.visual_hash": {
      "name": "Similar file index",
      "content": "<p>Build visual fingerprints under Maintenance to compare preview frames. Technical reliability and matching thresholds are described in the duplicate settings.</p>"
    },
    "settings.semantic_index": {
      "name": "Semantic search index",
      "content": "<p>Build the CLIP index under Maintenance to enable semantic search. Download the model when requested and monitor the progress in this section.</p>"
    },
    "settings.auto_chapters": {
      "name": "Automatic chapters",
      "content": "<p>Generate automatic chapters under Media processing. This is a library processing task, separate from player preferences.</p>"
    },
    "settings.media_created": {
      "name": "Media creation dates",
      "content": "<p>Fill missing media creation dates under Maintenance.</p>"
    },
    "settings.tag_upscale": {
      "name": "Upscale tag images",
      "content": "<p>Process tag images with AI under Maintenance. Existing model download and task controls remain in this section.</p>"
    },
    "settings.history": {
      "name": "Change history",
      "content": "<p>Open Data & backups → Change history to inspect recorded edits and the available recovery actions.</p>"
    },
    "settings.license": {
      "name": "License",
      "content": "<p>About contains activation status, the activation key and device management. Store builds display the store license instead.</p>"
    },
    "settings.conversion": {
      "name": "Permanent conversion",
      "content": "<p>Viewing → Video player contains conversion quality and maximum output resolution. Economy produces smaller files, Balanced is the recommended preset, and High quality produces larger files. The resolution cap never enlarges a smaller source. These options affect permanent conversions; automatic playback transcoding has its own switch. The transcode cache can be cleared in the same section.</p>"
    }
  },
  "ru": {
    "sets": {
      "name": "Настройки",
      "content": "<p>Основные · Внешний вид · Просмотр · Библиотека и теги · Обработка медиа · Обслуживание · Файлы, пути и дубликаты · Источники и импорт · Данные и резервные копии · Плагины · О программе.</p><p>Поиск по настройкам.</p><p>Старые ссылки на вкладки и секции продолжают работать. Для перехода к параметру используйте поиск над меню настроек. Быстрые теги и закрепление полей доступны без переключателя «Расширенные».</p>"
    },
    "settings.general": {
      "name": "Основные",
      "content": "<p>Язык, поведение приложения, доступ и безопасность.</p>"
    },
    "settings.appearance": {
      "name": "Внешний вид",
      "content": "<p>Тема, цвета, масштаб, навигация, карточки, фильтры, редактор, интервалы и пагинация. Слайд-шоу перенесено в Просмотр, режим SFW — в Основные → Доступ и безопасность.</p>"
    },
    "settings.viewing": {
      "name": "Просмотр",
      "content": "<p>Видеоплеер, превью и слайд-шоу.</p>"
    },
    "settings.video": {
      "name": "Просмотр",
      "content": "<p>Видеоплеер, превью и слайд-шоу.</p>"
    },
    "settings.library": {
      "name": "Библиотека и теги",
      "content": "<p>Поля метаданных, типы медиа и работа с тегами.</p>"
    },
    "settings.files": {
      "name": "Источники и импорт",
      "content": "<p>Отслеживаемые папки, облако, NAS и импорт.</p>"
    },
    "settings.maintenance": {
      "name": "Обслуживание",
      "content": "<p>Здоровье библиотеки, данные медиа и очистка.</p>"
    },
    "database": {
      "name": "Данные и резервные копии",
      "content": "<p>Библиотеки, резервные копии и история.</p>"
    },
    "settings.plugins": {
      "name": "Плагины",
      "content": "<p>Установка и управление расширениями.</p>"
    },
    "settings.about": {
      "name": "О программе",
      "content": "<p>Лицензия и информация о приложении.</p>"
    },
    "settings.search": {
      "name": "Поиск по настройкам",
      "content": "<p>Введите название или описание параметра. Поиск учитывает зависимые пункты, даже когда их раздел не открыт. Выберите результат или нажмите Enter, чтобы перейти к секции. Escape очищает запрос. Настройки плагинов появляются в поиске, когда их панели доступны.</p>"
    },
    "settings.security": {
      "name": "Доступ и безопасность",
      "content": "<p>Основные → Доступ и безопасность: доступ через локальную сеть и браузер, пароль, подсказка пароля, автоблокировка при бездействии и режим SFW.</p>"
    },
    "settings.navigation": {
      "name": "Навигация",
      "content": "<p>В разделе Внешний вид → Навигация можно изменить положение панели и видимость плейлистов, маркеров и корзины.</p>"
    },
    "settings.slideshow": {
      "name": "Слайд-шоу изображений",
      "content": "<p>В разделе Просмотр находятся интервал слайд-шоу и повтор. Виртуальная отрисовка автоматически включается для поддерживаемых сеток карточек.</p>"
    },
    "settings.tag_categories": {
      "name": "Категории тегов",
      "content": "<p>Создавайте и редактируйте категории в разделе Библиотека и теги. Здесь же выбирается категория по умолчанию.</p>"
    },
    "settings.chip_recipes": {
      "name": "Рецепты",
      "content": "<p>Импорт, предварительный просмотр и экспорт готовых структур каталога находятся в разделе Библиотека и теги.</p>"
    },
    "settings.sources.accounts": {
      "name": "Облако и NAS",
      "content": "<p>Источники и импорт объединяют отслеживаемые папки, облачные аккаунты, просмотр NAS и параметры импорта. Здесь же появляются включённые плагины импорта.</p><p>Для Google Drive, OneDrive и Dropbox нужен собственный OAuth-клиент у каждого провайдера. Вход выполняется на сервере MediaChips. На том же компьютере страница согласия закрывается сама. С другого устройства (NAS, Docker) провайдер перенаправит на страницу, которая не откроется: скопируйте полный адрес из адресной строки и вставьте его в поле в окне аккаунта. Ссылка действует 10 минут.</p><p>Дополнительные аккаунты Google Drive могут использовать клиент основного Google Drive.</p>"
    },
    "settings.metadata_transfer": {
      "name": "Перенос метаданных",
      "content": "<p>Откройте Источники и импорт → Перенос метаданных для импорта или экспорта. Проверьте параметры диалога перед применением.</p>"
    },
    "settings.duplicates": {
      "name": "Дубликаты и копии",
      "content": "<p>Откройте раздел «Файлы, пути и дубликаты». Выберите тип медиа и способ сравнения, затем откройте просмотр результатов. Сходство, проверка файлов и автоматическое обнаружение копий находятся на той же странице. Перед объединением проверьте основной файл и действия с остальными файлами.</p>"
    },
    "settings.visual_hash": {
      "name": "Индекс похожих файлов",
      "content": "<p>Подготовьте визуальные отпечатки в разделе Обслуживание для сравнения кадров превью. Надёжность признаков и пороги сходства настраиваются в поиске дубликатов.</p>"
    },
    "settings.semantic_index": {
      "name": "Индекс семантического поиска",
      "content": "<p>Подготовьте индекс CLIP в разделе Обслуживание. При необходимости загрузите модель и следите за прогрессом задачи в этой секции.</p>"
    },
    "settings.auto_chapters": {
      "name": "Автоматические главы",
      "content": "<p>Генерация автоматических глав находится в разделе Обработка медиа. Это обработка библиотеки, отдельная от параметров плеера.</p>"
    },
    "settings.media_created": {
      "name": "Даты создания медиа",
      "content": "<p>Заполните отсутствующие даты создания файлов в разделе Обслуживание.</p>"
    },
    "settings.tag_upscale": {
      "name": "Увеличение изображений тегов",
      "content": "<p>AI-обработка изображений тегов находится в разделе Обслуживание. В этой секции доступны загрузка модели и управление задачей.</p>"
    },
    "settings.history": {
      "name": "История изменений",
      "content": "<p>Откройте Данные и резервные копии → История изменений для просмотра записанных правок и доступных действий восстановления.</p>"
    },
    "settings.license": {
      "name": "Лицензия",
      "content": "<p>В разделе О программе находятся статус активации, ключ и управление устройствами. В сборке магазина отображается лицензия магазина.</p>"
    },
    "settings.conversion": {
      "name": "Постоянная конвертация",
      "content": "<p>В разделе Просмотр → Видеоплеер находятся качество конвертации и максимальное разрешение. Экономный режим уменьшает размер файла, сбалансированный рекомендуется по умолчанию, высокое качество создаёт файлы большего размера. Ограничение разрешения не увеличивает исходное видео меньшего размера. Эти параметры относятся к постоянной конвертации; автоматическое перекодирование при воспроизведении включается отдельно. В той же секции можно очистить кеш перекодирования.</p>"
    }
  },
  "de": {
    "sets": {
      "name": "Einstellungen",
      "content": "<p>Allgemein · Darstellung · Wiedergabe · Bibliothek & Tags · Medienverarbeitung · Wartung · Quellen & Import · Dateien, Pfade & Duplikate · Daten & Sicherungen · Plugins · Über.</p><p>Einstellungen durchsuchen.</p>"
    },
    "settings.general": {
      "name": "Allgemein",
      "content": "<p>Sprache, Verhalten, Zugriff und Sicherheit.</p>"
    },
    "settings.appearance": {
      "name": "Darstellung",
      "content": "<p>Design, Navigation, Karten und Layout.</p>"
    },
    "settings.viewing": {
      "name": "Wiedergabe",
      "content": "<p>Videoplayer, Vorschau und Diashow.</p>"
    },
    "settings.video": {
      "name": "Wiedergabe",
      "content": "<p>Videoplayer, Vorschau und Diashow.</p>"
    },
    "settings.library": {
      "name": "Bibliothek & Tags",
      "content": "<p>Metadatenfelder, Medientypen und Tags.</p>"
    },
    "settings.files": {
      "name": "Quellen & Import",
      "content": "<p>Überwachte Ordner, Cloud-Konten, NAS und Import.</p>"
    },
    "settings.maintenance": {
      "name": "Verarbeitung & Wartung",
      "content": "<p>Vorschau, Suchindizes, KI, Duplikate und Dateiwiederherstellung.</p>"
    },
    "database": {
      "name": "Daten & Sicherungen",
      "content": "<p>Bibliotheken, Sicherungen und Verlauf.</p>"
    },
    "settings.plugins": {
      "name": "Plugins",
      "content": "<p>Erweiterungen installieren und verwalten.</p>"
    },
    "settings.about": {
      "name": "Über",
      "content": "<p>Lizenz und Anwendungsinformationen.</p>"
    },
    "markers.suggested_moments": {
      name: "Ähnliche Szenen finden",
      content: "<p>Markieren Sie einige Beispielszenen mit einem Tag. Über <b>Ähnliche Momente finden</b> auf der Tag-Seite finden Sie visuell ähnliche Szenen in der Bibliothek, ohne jedes Video manuell zu durchsuchen. Die Suche verwendet das CLIP-Modell und indexierte Videovorschauen.</p><p>Öffnen Sie ein Vorschaubild, um das Einzelbild zu prüfen, oder klicken Sie auf den Zeitpunkt, um die Szene abzuspielen. Die Uhr mit Häkchen kennzeichnet das Einzelbild am exakten Zeitpunkt. Das Bildsymbol steht für ein Video-Vorschaubild, dessen Zeitpunkt abweichen kann.</p><p>Bestätigen Sie einen Treffer, um einen Marker mit demselben Tag zu erstellen. Bestätigte Marker dienen als Beispiele für spätere Suchen. Abgelehnte Treffer verschwinden aus der Liste und stufen ähnliche Einzelbilder in künftigen Ergebnissen herab.</p>",
    },
    "settings.search": {
      name: "Sucheinstellungen",
      content: "<p>Suchen Sie nach Namen oder Beschreibung einer Einstellung. Auch abhängige Bedienelemente werden gefunden, wenn ihr Bereich geschlossen ist. Wählen Sie ein Ergebnis oder drücken Sie Enter, um den Bereich zu öffnen. Esc leert die Suche. Es erscheinen nur verfügbare Plugin-Bereiche.</p>",
    },
    "settings.security": {
      name: "Zugriff und Sicherheit",
      content: "<p>Unter Allgemein → Sicherheit finden Sie LAN- und Browserzugriff, Passwortschutz, Passworthinweise, automatische Sperre bei Inaktivität und den SFW-Modus.</p>",
    },
    "settings.navigation": {
      name: "Navigation",
      content: "<p>Unter Darstellung → Navigation legen Sie die Position der Navigationsleiste fest und ob Wiedergabelisten, Marker und Papierkorb angezeigt werden.</p>",
    },
    "settings.slideshow": {
      name: "Bild-Diashow",
      content: "<p>Unter Wiedergabe legen Sie das Diashow-Intervall und die Wiederholung fest. Die virtualisierte Darstellung wird für unterstützte Kartenraster automatisch aktiviert.</p>",
    },
    "settings.tag_categories": {
      name: "Tag-Kategorien",
      content: "<p>Unter Bibliothek & Tags erstellen und verwalten Sie Tag-Kategorien und wählen die Standardkategorie.</p>",
    },
    "settings.chip_recipes": {
      name: "Chip-Rezepte",
      content: "<p>Unter Bibliothek & Tags können Sie wiederverwendbare Katalogstrukturen importieren, in der Vorschau prüfen und exportieren.</p>",
    },
    "settings.sources.accounts": {
      name: "Cloud und NAS",
      content: "<p>Quellen & Import umfasst überwachte Ordner, Cloud-Konten, NAS-Zugriff und Importoptionen. Aktivierte Import-Plugins erscheinen ebenfalls hier.</p><p>Google Drive, OneDrive und Dropbox benötigen jeweils einen eigenen OAuth-Client beim Anbieter. Die Anmeldung läuft auf dem MediaChips-Server. Auf demselben Computer schließt sich die Zustimmungsseite von selbst. Von einem anderen Gerät (NAS, Docker) leitet der Anbieter auf eine Seite weiter, die sich nicht öffnet: Kopieren Sie die vollständige Adresse aus der Adressleiste und fügen Sie sie in das Feld im Kontodialog ein. Der Link ist 10 Minuten gültig.</p><p>Weitere Google-Drive-Konten können den Client des Haupt-Google-Drive nutzen.</p>",
    },
    "settings.metadata_transfer": {
      name: "Übertragung von Metadaten",
      content: "<p>Unter Quellen & Import → Metadaten importieren und exportieren importieren und exportieren Sie Metadaten. Prüfen Sie die Angaben im Dialog, bevor Sie Änderungen anwenden.</p>",
    },
    "settings.duplicates": {
      name: "Duplikate und Kopien",
      content: "<p>Öffnen Sie Dateien, Pfade & Duplikate → Doppelte Karten suchen. Wählen Sie Medientyp und Vergleichsmethode und prüfen Sie die Treffer. Hier konfigurieren Sie Ähnlichkeit, Dateiprüfung und automatische Kopiensuche. Prüfen Sie vor dem Zusammenführen die Hauptdatei und den Umgang mit den übrigen Dateien.</p>",
    },
    "settings.visual_hash": {
      name: "Index für ähnliche Dateien",
      content: "<p>Erstellen Sie unter Verarbeitung & Wartung visuelle Fingerabdrücke zum Vergleichen von Vorschaubildern. Hinweise zur Zuverlässigkeit und zu den Schwellenwerten finden Sie in den Einstellungen der Duplikatsuche.</p>",
    },
    "settings.semantic_index": {
      name: "Index für die semantische Suche",
      content: "<p>Erstellen Sie unter Verarbeitung & Wartung den CLIP-Index für die semantische Suche. Laden Sie das Modell herunter, wenn Sie dazu aufgefordert werden. Den Fortschritt sehen Sie in diesem Bereich.</p>",
    },
    "settings.auto_chapters": {
      name: "Automatische Kapitel",
      content: "<p>Erstellen Sie automatische Kapitel unter Medienverarbeitung. Dies ist ein Verarbeitungsvorgang für die Bibliothek. Die Player-Einstellungen werden separat konfiguriert.</p>",
    },
    "settings.media_created": {
      name: "Erstellungsdatum von Medien",
      content: "<p>Ergänzen Sie fehlende Erstellungsdaten der Medien unter Verarbeitung & Wartung.</p>",
    },
    "settings.tag_upscale": {
      name: "Tag-Bilder hochskalieren",
      content: "<p>Bearbeiten Sie Tag-Bilder mit KI unter Verarbeitung & Wartung. Dort finden Sie auch den Modell-Download und die Steuerung des Vorgangs.</p>",
    },
    "settings.history": {
      name: "Änderungsverlauf",
      content: "<p>Öffnen Sie Daten & Sicherungen → Änderungsverlauf und Rückgängig, um erfasste Änderungen und verfügbare Wiederherstellungsoptionen zu prüfen.</p>",
    },
    "settings.license": {
      name: "Lizenz",
      content: "<p>Unter Über finden Sie Aktivierungsstatus, Aktivierungsschlüssel und Geräteverwaltung. Versionen aus einem App-Store zeigen stattdessen die Store-Lizenz.</p>",
    },
    "settings.conversion": {
      name: "Dauerhafte Konvertierung",
      content: "<p>Unter Wiedergabe → Videoplayer legen Sie Konvertierungsqualität und maximale Ausgabeauflösung fest. „Sparsam“ erzeugt kleinere Dateien, „Ausgewogen“ ist die empfohlene Voreinstellung und „Hohe Qualität“ erzeugt größere Dateien. Kleinere Quellen werden nicht hochskaliert. Diese Optionen gelten für dauerhafte Konvertierungen. Die automatische Transcodierung bei der Wiedergabe hat einen eigenen Schalter. Hier können Sie auch den Transcodierungs-Cache leeren.</p>",
    },
  },
  "es": {
    "sets": {
      "name": "Ajustes",
      "content": "<p>General · Apariencia · Visualización · Biblioteca y etiquetas · Procesamiento multimedia · Mantenimiento · Fuentes e importación · Archivos, rutas y duplicados · Datos y copias de seguridad · Plugins · Acerca de.</p><p>Buscar en ajustes.</p>"
    },
    "settings.general": {
      "name": "General",
      "content": "<p>Idioma, comportamiento, acceso y seguridad.</p>"
    },
    "settings.appearance": {
      "name": "Apariencia",
      "content": "<p>Tema, navegación, tarjetas y diseño.</p>"
    },
    "settings.viewing": {
      "name": "Visualización",
      "content": "<p>Reproductor, vistas previas y presentaciones.</p>"
    },
    "settings.video": {
      "name": "Visualización",
      "content": "<p>Reproductor, vistas previas y presentaciones.</p>"
    },
    "settings.library": {
      "name": "Biblioteca y etiquetas",
      "content": "<p>Campos de metadatos, tipos de medios y etiquetas.</p>"
    },
    "settings.files": {
      "name": "Fuentes e importación",
      "content": "<p>Carpetas vigiladas, nube, NAS e importación.</p>"
    },
    "settings.maintenance": {
      "name": "Procesamiento y mantenimiento",
      "content": "<p>Vistas previas, índices, IA, duplicados y recuperación.</p>"
    },
    "database": {
      "name": "Datos y copias de seguridad",
      "content": "<p>Bibliotecas, copias e historial.</p>"
    },
    "settings.plugins": {
      "name": "Plugins",
      "content": "<p>Instalar y gestionar extensiones.</p>"
    },
    "settings.about": {
      "name": "Acerca de",
      "content": "<p>Licencia e información de la aplicación.</p>"
    },
    "markers.suggested_moments": {
      name: "Buscar momentos similares",
      content: "<p>Marca algunos momentos con una misma etiqueta y usa <b>Encontrar momentos similares</b> en su página para buscar escenas visualmente parecidas en la biblioteca. Así evitas recorrer cada vídeo manualmente. La búsqueda usa el modelo CLIP y las vistas previas indexadas.</p><p>Abre una miniatura para revisar el fotograma o pulsa un instante para reproducir la escena. El reloj con una marca de verificación identifica un fotograma en el instante exacto. El icono de imagen indica una miniatura del vídeo que puede corresponder a otro instante.</p><p>Confirma una coincidencia para crear un marcador con la misma etiqueta. Los marcadores confirmados sirven como ejemplos para búsquedas posteriores. Rechazar una escena la quita de la lista y reduce la prioridad de fotogramas similares en futuros resultados.</p>",
    },
    "settings.search": {
      name: "Ajustes de búsqueda",
      content: "<p>Busca por el nombre o la descripción de un ajuste. Los resultados incluyen controles dependientes aunque su sección esté cerrada. Selecciona un resultado o pulsa Enter para abrir la sección. Esc borra la búsqueda. Solo aparecen los paneles de plugins disponibles.</p>",
    },
    "settings.security": {
      name: "Acceso y seguridad",
      content: "<p>En General → Seguridad se configuran el acceso por LAN y navegador, la protección y las pistas de contraseña, el bloqueo por inactividad y el modo SFW.</p>",
    },
    "settings.navigation": {
      name: "Navegación",
      content: "<p>En Apariencia → Navegación puedes configurar la posición de la barra de navegación y la visibilidad de las listas de reproducción, los marcadores y la papelera.</p>",
    },
    "settings.slideshow": {
      name: "Presentación de imágenes",
      content: "<p>En Visualización se configuran el intervalo y la repetición de la presentación de imágenes. La renderización virtualizada se activa automáticamente en las cuadrículas de tarjetas compatibles.</p>",
    },
    "settings.tag_categories": {
      name: "Categorías de etiquetas",
      content: "<p>Crea y gestiona categorías de etiquetas en Biblioteca y etiquetas. Aquí también puedes elegir la categoría predeterminada.</p>",
    },
    "settings.chip_recipes": {
      name: "Recetas de campos",
      content: "<p>Importa, revisa y exporta estructuras de catálogo reutilizables en Biblioteca y etiquetas.</p>",
    },
    "settings.sources.accounts": {
      name: "Nube y NAS",
      content: "<p>Fuentes e importación reúne carpetas supervisadas, cuentas en la nube, exploración del NAS y opciones de importación. Los plugins de importación aparecen aquí cuando están activados.</p><p>Google Drive, OneDrive y Dropbox necesitan tu propio cliente OAuth en cada proveedor. El inicio de sesión se realiza en el servidor de MediaChips. En el mismo equipo, la página de consentimiento se cierra sola. Desde otro dispositivo (NAS, Docker), el proveedor redirige a una página que no se abre: copia la dirección completa de la barra de direcciones y pégala en el campo del diálogo de la cuenta. El enlace es válido durante 10 minutos.</p><p>Las cuentas adicionales de Google Drive pueden reutilizar el cliente de Google Drive principal.</p>",
    },
    "settings.metadata_transfer": {
      name: "Transferencia de metadatos",
      content: "<p>Usa Fuentes e importación → Importar y exportar metadatos para importar o exportar metadatos. Revisa el diálogo antes de aplicar cambios.</p>",
    },
    "settings.duplicates": {
      name: "Duplicados y copias",
      content: "<p>Abre Archivos, rutas y duplicados → Buscar tarjetas duplicadas. Elige el tipo de contenido y el método de comparación y revisa los resultados. Aquí configuras la similitud, la verificación y la búsqueda automática de copias. Antes de fusionar, revisa el archivo principal y qué se hará con cada archivo.</p>",
    },
    "settings.visual_hash": {
      name: "Índice de archivos similares",
      content: "<p>Genera huellas visuales en Mantenimiento para comparar fotogramas de vista previa. La fiabilidad y los umbrales se explican en los ajustes de búsqueda de duplicados.</p>",
    },
    "settings.semantic_index": {
      name: "Índice de búsqueda semántica",
      content: "<p>Crea el índice CLIP en Mantenimiento para activar la búsqueda semántica. Descarga el modelo cuando se solicite y consulta el progreso en esta sección.</p>",
    },
    "settings.auto_chapters": {
      name: "Capítulos automáticos",
      content: "<p>Genera capítulos automáticos en Procesamiento multimedia. Es una tarea de procesamiento de la biblioteca. Las preferencias del reproductor se configuran por separado.</p>",
    },
    "settings.media_created": {
      name: "Fechas de creación de archivos multimedia",
      content: "<p>Completa las fechas de creación que falten en Mantenimiento.</p>",
    },
    "settings.tag_upscale": {
      name: "Aumentar la resolución de las imágenes de etiquetas",
      content: "<p>Procesa las imágenes de etiquetas con IA en Mantenimiento. La descarga del modelo y los controles de la tarea están en esta sección.</p>",
    },
    "settings.history": {
      name: "Historial de cambios",
      content: "<p>Abre Datos y copias de seguridad → Historial de cambios y deshacer para revisar las ediciones registradas y las opciones de restauración disponibles.</p>",
    },
    "settings.license": {
      name: "Licencia",
      content: "<p>Acerca de muestra el estado de activación, la clave y la gestión de dispositivos. Las versiones de tienda muestran la licencia de la tienda.</p>",
    },
    "settings.conversion": {
      name: "Conversión permanente",
      content: "<p>En Visualización → Reproductor de video se configuran la calidad de conversión y la resolución máxima. El modo económico genera archivos más pequeños, el equilibrado es el recomendado y el de alta calidad genera archivos más grandes. El límite de resolución no amplía vídeos más pequeños. Estas opciones se aplican a conversiones permanentes. La transcodificación automática al reproducir tiene su propio interruptor. En esta sección también puedes borrar la caché de transcodificación.</p>",
    },
  },
  "fr": {
    "sets": {
      "name": "Paramètres",
      "content": "<p>Général · Apparence · Lecture · Bibliothèque et tags · Traitement des médias · Maintenance · Fichiers, chemins et doublons · Sources et importation · Données et sauvegardes · Plugins · À propos.</p><p>Rechercher dans les paramètres.</p>"
    },
    "settings.general": {
      "name": "Général",
      "content": "<p>Langue, comportement, accès et sécurité.</p>"
    },
    "settings.appearance": {
      "name": "Apparence",
      "content": "<p>Thème, navigation, cartes et disposition.</p>"
    },
    "settings.viewing": {
      "name": "Lecture",
      "content": "<p>Lecteur vidéo, aperçus et diaporamas.</p>"
    },
    "settings.video": {
      "name": "Lecture",
      "content": "<p>Lecteur vidéo, aperçus et diaporamas.</p>"
    },
    "settings.library": {
      "name": "Bibliothèque et tags",
      "content": "<p>Champs de métadonnées, types de médias et tags.</p>"
    },
    "settings.files": {
      "name": "Sources et importation",
      "content": "<p>Dossiers surveillés, cloud, NAS et importation.</p>"
    },
    "settings.maintenance": {
      "name": "Traitement et maintenance",
      "content": "<p>Aperçus, index, IA, doublons et récupération.</p>"
    },
    "database": {
      "name": "Données et sauvegardes",
      "content": "<p>Bibliothèques, sauvegardes et historique.</p>"
    },
    "settings.plugins": {
      "name": "Plugins",
      "content": "<p>Installer et gérer les extensions.</p>"
    },
    "settings.about": {
      "name": "À propos",
      "content": "<p>Licence et informations sur l’application.</p>"
    },
    "markers.suggested_moments": {
      name: "Rechercher des moments similaires",
      content: "<p>Marquez quelques moments avec un même tag, puis utilisez <b>Trouver des moments similaires</b> sur sa page pour chercher des scènes visuellement proches dans la bibliothèque. Cela évite de parcourir chaque vidéo manuellement. La recherche utilise le modèle CLIP et les aperçus vidéo indexés.</p><p>Ouvrez une vignette pour examiner l’image ou cliquez sur un instant pour lire la scène. L’horloge avec une coche désigne une image à l’instant exact. L’icône d’image désigne une vignette vidéo pouvant correspondre à un autre instant.</p><p>Confirmez une correspondance pour créer un marqueur avec le même tag. Les marqueurs confirmés servent d’exemples pour les recherches suivantes. Rejeter une scène la retire de la liste et fait reculer les images similaires dans les futurs résultats.</p>",
    },
    "settings.search": {
      name: "Paramètres de recherche",
      content: "<p>Recherchez un paramètre par son nom ou sa description. Les résultats incluent les commandes dépendantes, même si leur section est fermée. Sélectionnez un résultat ou appuyez sur Entrée pour l’ouvrir. Échap efface la recherche. Seuls les panneaux de plugins disponibles sont affichés.</p>",
    },
    "settings.security": {
      name: "Accès et sécurité",
      content: "<p>La section Général → Sécurité regroupe l’accès par réseau local et navigateur, la protection et les indices de mot de passe, le verrouillage en cas d’inactivité et le mode SFW.</p>",
    },
    "settings.navigation": {
      name: "Navigation",
      content: "<p>Dans Apparence → Navigation, configurez la position de la barre de navigation et l’affichage des listes de lecture, des marqueurs et de la corbeille.</p>",
    },
    "settings.slideshow": {
      name: "Diaporama d’images",
      content: "<p>La section Lecture contient l’intervalle et la lecture en boucle du diaporama. Le rendu virtualisé s’active automatiquement pour les grilles de cartes prises en charge.</p>",
    },
    "settings.tag_categories": {
      name: "Catégories de tags",
      content: "<p>Créez et gérez les catégories de tags dans Bibliothèque et tags. Vous pouvez aussi y choisir la catégorie par défaut.</p>",
    },
    "settings.chip_recipes": {
      name: "Recettes de champs",
      content: "<p>Importez, prévisualisez et exportez des structures de catalogue réutilisables dans Bibliothèque et tags.</p>",
    },
    "settings.sources.accounts": {
      name: "Cloud et NAS",
      content: "<p>Sources et importation regroupe les dossiers surveillés, les comptes cloud, l’exploration NAS et les options d’importation. Les plugins d’importation activés y apparaissent également.</p><p>Google Drive, OneDrive et Dropbox nécessitent votre propre client OAuth chez chaque fournisseur. La connexion s’effectue sur le serveur MediaChips. Sur le même ordinateur, la page de consentement se ferme d’elle-même. Depuis un autre appareil (NAS, Docker), le fournisseur redirige vers une page qui ne s’ouvre pas : copiez l’adresse complète depuis la barre d’adresse et collez-la dans le champ de la fenêtre du compte. Le lien est valable 10 minutes.</p><p>Les comptes Google Drive supplémentaires peuvent réutiliser le client Google Drive principal.</p>",
    },
    "settings.metadata_transfer": {
      name: "Transfert de métadonnées",
      content: "<p>Utilisez Sources et importation → Importer et exporter les métadonnées pour importer ou exporter des métadonnées. Vérifiez le contenu de la fenêtre avant d’appliquer les modifications.</p>",
    },
    "settings.duplicates": {
      name: "Doublons et copies",
      content: "<p>Ouvrez Fichiers, chemins et doublons → Rechercher les fiches en double. Choisissez le type de média et la méthode de comparaison, puis examinez les résultats. Configurez ici la similarité, la vérification et la recherche automatique de copies. Avant de fusionner, vérifiez le fichier principal et les actions prévues pour chaque fichier.</p>",
    },
    "settings.visual_hash": {
      name: "Index des fichiers similaires",
      content: "<p>Créez les empreintes visuelles dans Traitement et maintenance pour comparer les images d’aperçu. La fiabilité et les seuils sont décrits dans les paramètres de recherche de doublons.</p>",
    },
    "settings.semantic_index": {
      name: "Index de recherche sémantique",
      content: "<p>Créez l’index CLIP dans Traitement et maintenance pour activer la recherche sémantique. Téléchargez le modèle lorsque l’application le demande et suivez la progression dans cette section.</p>",
    },
    "settings.auto_chapters": {
      name: "Chapitres automatiques",
      content: "<p>Générez des chapitres automatiques dans Traitement des médias. Il s’agit d’un traitement de la bibliothèque. Les préférences du lecteur se règlent séparément.</p>",
    },
    "settings.media_created": {
      name: "Dates de création des médias",
      content: "<p>Complétez les dates de création manquantes dans Traitement et maintenance.</p>",
    },
    "settings.tag_upscale": {
      name: "Augmenter la résolution des images de tags",
      content: "<p>Traitez les images des tags avec l’IA dans Traitement et maintenance. Le téléchargement du modèle et les commandes de la tâche se trouvent dans cette section.</p>",
    },
    "settings.history": {
      name: "Historique des modifications",
      content: "<p>Ouvrez Données et sauvegardes → Historique des modifications et annulation pour consulter les modifications enregistrées et les options de restauration disponibles.</p>",
    },
    "settings.license": {
      name: "Licence",
      content: "<p>À propos affiche l’état d’activation, la clé et la gestion des appareils. Les versions distribuées en boutique affichent la licence de celle-ci.</p>",
    },
    "settings.conversion": {
      name: "Conversion permanente",
      content: "<p>Dans Lecture → Lecteur vidéo, réglez la qualité de conversion et la résolution maximale. Le mode économique produit des fichiers plus petits, le mode équilibré est recommandé et la haute qualité produit des fichiers plus volumineux. La résolution maximale n’agrandit pas les vidéos plus petites. Ces options concernent les conversions permanentes. Le transcodage automatique pendant la lecture dispose de son propre réglage. Vous pouvez aussi vider le cache de transcodage ici.</p>",
    },
  },
  "pt": {
    "sets": {
      "name": "Configurações",
      "content": "<p>Geral · Aparência · Visualização · Biblioteca e tags · Processamento de mídia · Manutenção · Fontes e importação · Arquivos, caminhos e duplicatas · Dados e backups · Plugins · Sobre.</p><p>Pesquisar configurações.</p>"
    },
    "settings.general": {
      "name": "Geral",
      "content": "<p>Idioma, comportamento, acesso e segurança.</p>"
    },
    "settings.appearance": {
      "name": "Aparência",
      "content": "<p>Tema, navegação, cartões e layout.</p>"
    },
    "settings.viewing": {
      "name": "Visualização",
      "content": "<p>Player de vídeo, prévias e slides.</p>"
    },
    "settings.video": {
      "name": "Visualização",
      "content": "<p>Player de vídeo, prévias e slides.</p>"
    },
    "settings.library": {
      "name": "Biblioteca e tags",
      "content": "<p>Campos de metadados, tipos de mídia e tags.</p>"
    },
    "settings.files": {
      "name": "Fontes e importação",
      "content": "<p>Pastas monitoradas, nuvem, NAS e importação.</p>"
    },
    "settings.maintenance": {
      "name": "Processamento e manutenção",
      "content": "<p>Prévias, índices, IA, duplicados e recuperação.</p>"
    },
    "database": {
      "name": "Dados e backups",
      "content": "<p>Bibliotecas, backups e histórico.</p>"
    },
    "settings.plugins": {
      "name": "Plugins",
      "content": "<p>Instalar e gerenciar extensões.</p>"
    },
    "settings.about": {
      "name": "Sobre",
      "content": "<p>Licença e informações do aplicativo.</p>"
    },
    "markers.suggested_moments": {
      name: "Encontrar momentos semelhantes",
      content: "<p>Marque alguns momentos com a mesma tag e use <b>Encontrar momentos semelhantes</b> na página dela para buscar cenas visualmente parecidas na biblioteca. Assim você evita percorrer cada vídeo manualmente. A busca usa o modelo CLIP e as prévias de vídeo indexadas.</p><p>Abra uma miniatura para conferir o quadro ou clique em um instante para reproduzir a cena. O relógio com marca de seleção indica um quadro no instante exato. O ícone de imagem indica uma miniatura do vídeo que pode corresponder a outro instante.</p><p>Confirme uma correspondência para criar um marcador com a mesma tag. Os marcadores confirmados servem de exemplo para buscas futuras. Rejeitar uma cena a remove da lista e reduz a prioridade de quadros semelhantes nos próximos resultados.</p>",
    },
    "settings.search": {
      name: "Configurações de pesquisa",
      content: "<p>Busque pelo nome ou pela descrição de uma configuração. Os resultados incluem controles dependentes mesmo com a seção fechada. Selecione um resultado ou pressione Enter para abri-la. Esc limpa a busca. Apenas painéis de plugins disponíveis são exibidos.</p>",
    },
    "settings.security": {
      name: "Acesso e segurança",
      content: "<p>Em Geral → Segurança, configure o acesso pela rede local e pelo navegador, a proteção e as dicas de senha, o bloqueio por inatividade e o modo SFW.</p>",
    },
    "settings.navigation": {
      name: "Navegação",
      content: "<p>Em Aparência → Navegação, configure a posição da barra de navegação e a exibição de listas de reprodução, marcadores e lixeira.</p>",
    },
    "settings.slideshow": {
      name: "Apresentação de imagens",
      content: "<p>Em Visualização, configure o intervalo e a repetição da apresentação de imagens. A renderização virtualizada é ativada automaticamente nas grades de cartões compatíveis.</p>",
    },
    "settings.tag_categories": {
      name: "Categorias de tags",
      content: "<p>Crie e gerencie categorias de tags em Biblioteca e tags. Aqui também é possível escolher a categoria padrão.</p>",
    },
    "settings.chip_recipes": {
      name: "Receitas de campos",
      content: "<p>Importe, visualize e exporte estruturas de catálogo reutilizáveis em Biblioteca e tags.</p>",
    },
    "settings.sources.accounts": {
      name: "Nuvem e NAS",
      content: "<p>Fontes e importação reúne pastas monitoradas, contas na nuvem, navegação no NAS e opções de importação. Plugins de importação aparecem aqui quando ativados.</p><p>Google Drive, OneDrive e Dropbox precisam do seu próprio cliente OAuth em cada provedor. O login é feito no servidor do MediaChips. No mesmo computador, a página de consentimento fecha sozinha. Em outro dispositivo (NAS, Docker), o provedor redireciona para uma página que não abre: copie o endereço completo da barra de endereços e cole-o no campo da janela da conta. O link é válido por 10 minutos.</p><p>Contas adicionais do Google Drive podem reutilizar o cliente do Google Drive principal.</p>",
    },
    "settings.metadata_transfer": {
      name: "Transferência de metadados",
      content: "<p>Use Fontes e importação → Importar e exportar metadados para importar ou exportar metadados. Revise a janela antes de aplicar as alterações.</p>",
    },
    "settings.duplicates": {
      name: "Duplicatas e cópias",
      content: "<p>Abra Arquivos, caminhos e duplicatas → Encontrar cartões duplicados. Escolha o tipo de mídia e o método de comparação e revise os resultados. Configure aqui a semelhança, a verificação e a busca automática de cópias. Antes de mesclar, confira o arquivo principal e o tratamento de cada arquivo.</p>",
    },
    "settings.visual_hash": {
      name: "Índice de arquivos semelhantes",
      content: "<p>Gere impressões digitais visuais em Processamento e manutenção para comparar quadros de prévia. A confiabilidade e os limites são explicados nas configurações de busca de duplicatas.</p>",
    },
    "settings.semantic_index": {
      name: "Índice de pesquisa semântica",
      content: "<p>Crie o índice CLIP em Processamento e manutenção para ativar a busca semântica. Baixe o modelo quando solicitado e acompanhe o progresso nesta seção.</p>",
    },
    "settings.auto_chapters": {
      name: "Capítulos automáticos",
      content: "<p>Gere capítulos automáticos em Processamento de mídia. Esta é uma tarefa de processamento da biblioteca. As preferências do reprodutor são configuradas separadamente.</p>",
    },
    "settings.media_created": {
      name: "Datas de criação de mídia",
      content: "<p>Preencha as datas de criação ausentes em Processamento e manutenção.</p>",
    },
    "settings.tag_upscale": {
      name: "Aumentar a resolução das imagens de tags",
      content: "<p>Processe imagens de tags com IA em Processamento e manutenção. O download do modelo e os controles da tarefa ficam nesta seção.</p>",
    },
    "settings.history": {
      name: "Histórico de alterações",
      content: "<p>Abra Dados e backups → Histórico de alterações e desfazer para conferir as edições registradas e as opções de restauração disponíveis.</p>",
    },
    "settings.license": {
      name: "Licença",
      content: "<p>Sobre mostra o status de ativação, a chave e o gerenciamento de dispositivos. Versões de loja exibem a licença da loja.</p>",
    },
    "settings.conversion": {
      name: "Conversão permanente",
      content: "<p>Em Visualização → Reprodutor de vídeo, configure a qualidade de conversão e a resolução máxima. O modo econômico gera arquivos menores, o equilibrado é o recomendado e a alta qualidade gera arquivos maiores. O limite de resolução não amplia vídeos menores. Essas opções se aplicam às conversões permanentes. A transcodificação automática durante a reprodução tem seu próprio controle. O cache de transcodificação também pode ser limpo nesta seção.</p>",
    },
  },
  "ja": {
    "sets": {
      "name": "設定",
      "content": "<p>一般 · 外観 · 表示と再生 · ライブラリとタグ · メディア処理 · メンテナンス · ソースとインポート · ファイル、パス、重複 · データとバックアップ · プラグイン · このアプリについて.</p><p>設定を検索.</p>"
    },
    "settings.general": {
      "name": "一般",
      "content": "<p>言語、アプリの動作、アクセスとセキュリティ.</p>"
    },
    "settings.appearance": {
      "name": "外観",
      "content": "<p>テーマ、ナビゲーション、カードとレイアウト.</p>"
    },
    "settings.viewing": {
      "name": "表示と再生",
      "content": "<p>動画プレーヤー、プレビュー、スライドショー.</p>"
    },
    "settings.video": {
      "name": "表示と再生",
      "content": "<p>動画プレーヤー、プレビュー、スライドショー.</p>"
    },
    "settings.library": {
      "name": "ライブラリとタグ",
      "content": "<p>メタデータフィールド、メディア種類とタグ.</p>"
    },
    "settings.files": {
      "name": "ソースとインポート",
      "content": "<p>監視フォルダー、クラウド、NAS、インポート.</p>"
    },
    "settings.maintenance": {
      "name": "処理とメンテナンス",
      "content": "<p>プレビュー、検索インデックス、AI、重複とファイル復旧.</p>"
    },
    "database": {
      "name": "データとバックアップ",
      "content": "<p>ライブラリ、バックアップと履歴。</p>"
    },
    "settings.plugins": {
      "name": "プラグイン",
      "content": "<p>拡張機能のインストールと管理.</p>"
    },
    "settings.about": {
      "name": "このアプリについて",
      "content": "<p>ライセンスとアプリ情報.</p>"
    },
    "markers.suggested_moments": {
      name: "似た場面を探す",
      content: "<p>いくつかの場面に同じタグを付け、そのタグのページで<b>同様の瞬間を見つける</b>を使うと、ライブラリ内の見た目が似た場面を検索できます。動画を一つずつ手動で探す手間を省けます。検索には CLIP モデルとインデックス済みの動画プレビューを使用します。</p><p>サムネイルを開くとフレームを確認でき、時刻をクリックすると場面を再生できます。チェック付きの時計アイコンは指定時刻の正確なフレームを示します。画像アイコンは動画のサムネイルを示し、指定時刻と異なる場合があります。</p><p>候補を確定すると、同じタグ付きのマーカーを作成します。確定したマーカーは次回以降の検索の手本になります。不一致の候補を却下すると一覧から消え、以後の検索で似たフレームの順位が下がります。</p>",
    },
    "settings.search": {
      name: "検索設定",
      content: "<p>設定の名前や説明で検索できます。関連する設定項目は、そのセクションが閉じていても検索結果に含まれます。結果を選ぶか Enter を押すと該当セクションが開きます。Esc で検索をクリアできます。プラグインの設定は利用可能なものだけ表示されます。</p>",
    },
    "settings.security": {
      name: "アクセスとセキュリティ",
      content: "<p>「一般 → 安全」では、LAN やブラウザーからのアクセス、パスワード保護、ヒント、未操作時の自動ロック、SFW モードを設定できます。</p>",
    },
    "settings.navigation": {
      name: "ナビゲーション",
      content: "<p>「外観 → ナビゲーション」で、ナビゲーションバーの位置と、プレイリスト、マーカー、ゴミ箱の表示を設定できます。</p>",
    },
    "settings.slideshow": {
      name: "画像のスライドショー",
      content: "<p>「表示と再生」でスライドショーの間隔と繰り返しを設定できます。対応するカードグリッドでは、仮想化描画が自動的に有効になります。</p>",
    },
    "settings.tag_categories": {
      name: "タグのカテゴリ",
      content: "<p>「ライブラリとタグ」でタグのカテゴリを作成、管理できます。既定のカテゴリもここで選択します。</p>",
    },
    "settings.chip_recipes": {
      name: "チップのレシピ",
      content: "<p>「ライブラリとタグ」で、再利用可能なカタログ構造をインポート、プレビュー、エクスポートできます。</p>",
    },
    "settings.sources.accounts": {
      name: "クラウドと NAS",
      content: "<p>「ソースとインポート」には、監視フォルダー、クラウドアカウント、NAS の参照、インポート設定がまとまっています。有効にしたインポート用プラグインもここに表示されます。</p><p>Google Drive、OneDrive、Dropbox では、各プロバイダーで独自の OAuth クライアントが必要です。サインインは MediaChips サーバー上で行われます。同じコンピューターでは同意ページが自動的に閉じます。別のデバイス（NAS、Docker）からの場合、プロバイダーは開けないページにリダイレクトします。アドレスバーの完全な URL をコピーし、アカウントのダイアログの欄に貼り付けてください。リンクの有効期限は 10 分です。</p><p>追加の Google Drive アカウントはメインの Google Drive クライアントを再利用できます。</p>",
    },
    "settings.metadata_transfer": {
      name: "メタデータ転送",
      content: "<p>「ソースとインポート → メタデータのインポートとエクスポート」でメタデータをインポート、エクスポートできます。変更を適用する前にダイアログの内容を確認してください。</p>",
    },
    "settings.duplicates": {
      name: "重複とコピー",
      content: "<p>「ファイル、パス、重複 → 重複カードを検索」を開き、メディアの種類と比較方法を選んで結果を確認します。類似度、検証方法、コピーの自動検索もここで設定できます。結合前にメインファイルと各ファイルの処理方法を確認してください。</p>",
    },
    "settings.visual_hash": {
      name: "類似ファイルのインデックス",
      content: "<p>「処理とメンテナンス」でビジュアルフィンガープリントを作成し、プレビューのフレームを比較できます。判定の信頼性としきい値は、重複検索の設定に説明があります。</p>",
    },
    "settings.semantic_index": {
      name: "セマンティック検索インデックス",
      content: "<p>「処理とメンテナンス」で CLIP インデックスを作成すると、セマンティック検索を使えます。必要に応じてモデルをダウンロードし、このセクションで進行状況を確認してください。</p>",
    },
    "settings.auto_chapters": {
      name: "自動チャプター",
      content: "<p>「メディア処理」でチャプターを自動生成します。ライブラリの処理タスクで、プレーヤーの設定とは別に実行します。</p>",
    },
    "settings.media_created": {
      name: "メディアの作成日",
      content: "<p>「処理とメンテナンス」でメディアの未設定の作成日を補完できます。</p>",
    },
    "settings.tag_upscale": {
      name: "タグ画像の高解像度化",
      content: "<p>「処理とメンテナンス」でタグ画像を AI 処理できます。モデルのダウンロードやタスクの操作もこのセクションで行います。</p>",
    },
    "settings.history": {
      name: "変更履歴",
      content: "<p>「データとバックアップ → 変更履歴と取り消し」で記録された編集と、利用可能な復元操作を確認できます。</p>",
    },
    "settings.license": {
      name: "ライセンス",
      content: "<p>「このアプリについて」でライセンス認証の状態、認証キー、デバイス管理を確認できます。ストア版ではストアのライセンスが表示されます。</p>",
    },
    "settings.conversion": {
      name: "恒久的な変換",
      content: "<p>「表示と再生 → ビデオプレーヤー」で変換品質と最大出力解像度を設定できます。エコノミーはファイルを小さくし、バランスは推奨設定、高品質はファイルが大きくなります。元の動画が小さい場合、解像度の上限まで拡大することはありません。これらは保存する動画の変換に適用されます。再生時の自動トランスコードには別のスイッチがあります。トランスコードキャッシュもここで削除できます。</p>",
    },
  },
  "cn": {
    "sets": {
      "name": "设置",
      "content": "<p>常规 · 外观 · 查看与播放 · 媒体库与标签 · 媒体处理 · 维护 · 来源与导入 · 文件、路径与重复项 · 数据与备份 · 插件 · 关于.</p><p>搜索设置.</p>"
    },
    "settings.general": {
      "name": "常规",
      "content": "<p>语言、应用行为、访问与安全.</p>"
    },
    "settings.appearance": {
      "name": "外观",
      "content": "<p>主题、导航、卡片和布局.</p>"
    },
    "settings.viewing": {
      "name": "查看与播放",
      "content": "<p>视频播放器、预览和幻灯片.</p>"
    },
    "settings.video": {
      "name": "查看与播放",
      "content": "<p>视频播放器、预览和幻灯片.</p>"
    },
    "settings.library": {
      "name": "媒体库与标签",
      "content": "<p>元数据字段、媒体类型和标签.</p>"
    },
    "settings.files": {
      "name": "来源与导入",
      "content": "<p>监视文件夹、云端账户、NAS 和导入.</p>"
    },
    "settings.maintenance": {
      "name": "处理与维护",
      "content": "<p>预览、搜索索引、AI、重复文件和恢复.</p>"
    },
    "database": {
      "name": "数据与备份",
      "content": "<p>媒体库、备份和历史记录。</p>"
    },
    "settings.plugins": {
      "name": "插件",
      "content": "<p>安装和管理扩展.</p>"
    },
    "settings.about": {
      "name": "关于",
      "content": "<p>许可证和应用信息.</p>"
    },
    "markers.suggested_moments": {
      name: "查找相似片段",
      content: "<p>先为几个示例片段添加同一标签，再在该标签页面点击<b>查找类似的时刻</b>，即可在资料库中寻找画面相似的场景，无需逐个视频手动查找。搜索使用 CLIP 模型和已建立索引的视频预览。</p><p>打开缩略图可查看画面，点击时间点可播放场景。带勾选标记的时钟图标表示精确时间点的画面，图片图标表示视频缩略图，其画面时间可能与标记不同。</p><p>确认匹配会创建带有同一标签的标记，并为后续搜索提供示例。排除不匹配的片段会将其移出列表，并降低相似画面在后续结果中的排序。</p>",
    },
    "settings.search": {
      name: "搜索设置",
      content: "<p>按设置名称或说明搜索。即使相关区域尚未打开，结果也会包含有依赖条件的控件。选择结果或按 Enter 可打开对应区域，按 Esc 可清空搜索。结果中只显示当前可用的插件面板。</p>",
    },
    "settings.security": {
      name: "访问与安全",
      content: "<p>在“常规 → 安全”中可设置局域网和浏览器访问、密码保护、密码提示、闲置自动锁定和 SFW 模式。</p>",
    },
    "settings.navigation": {
      name: "导航",
      content: "<p>在“外观 → 导航”中可设置导航栏位置，以及是否显示播放列表、标记和回收站。</p>",
    },
    "settings.slideshow": {
      name: "图片幻灯片",
      content: "<p>在“查看与播放”中可设置幻灯片间隔和循环播放。支持的卡片网格会自动启用虚拟化渲染。</p>",
    },
    "settings.tag_categories": {
      name: "标签类别",
      content: "<p>在“媒体库与标签”中创建和管理标签类别，也可在此选择默认类别。</p>",
    },
    "settings.chip_recipes": {
      name: "字段配方",
      content: "<p>在“媒体库与标签”中导入、预览和导出可重复使用的目录结构。</p>",
    },
    "settings.sources.accounts": {
      name: "云端与 NAS",
      content: "<p>“来源与导入”集中管理监视文件夹、云端账号、NAS 浏览和导入选项。启用后的导入插件也会出现在此处。</p><p>Google Drive、OneDrive 和 Dropbox 需要在各服务商处创建你自己的 OAuth 客户端。登录在 MediaChips 服务器上完成。在同一台电脑上，授权页面会自动关闭。从其他设备（NAS、Docker）登录时，服务商会跳转到一个无法打开的页面：请从地址栏复制完整地址，并粘贴到账号对话框中的输入框。链接 10 分钟内有效。</p><p>额外的 Google Drive 账号可以复用主 Google Drive 的客户端。</p>",
    },
    "settings.metadata_transfer": {
      name: "元数据传输",
      content: "<p>在“来源与导入 → 导入与导出元数据”中可导入或导出元数据。应用更改前，请先检查对话框中的内容。</p>",
    },
    "settings.duplicates": {
      name: "重复项与副本",
      content: "<p>打开“文件、路径与重复项 → 查找重复卡片”，选择媒体类型和比较方式，再查看匹配结果。可在此设置相似度、验证方式和自动副本搜索。合并前，请检查主文件及各文件的处理方式。</p>",
    },
    "settings.visual_hash": {
      name: "相似文件索引",
      content: "<p>在“处理与维护”中建立视觉指纹，以比较预览画面。可靠性和匹配阈值的说明见重复文件搜索设置。</p>",
    },
    "settings.semantic_index": {
      name: "语义搜索索引",
      content: "<p>在“处理与维护”中建立 CLIP 索引，以启用语义搜索。出现提示时下载模型，并在此处查看进度。</p>",
    },
    "settings.auto_chapters": {
      name: "自动章节",
      content: "<p>在“媒体处理”中生成自动章节。这是资料库处理任务，播放器偏好需另行设置。</p>",
    },
    "settings.media_created": {
      name: "媒体创建日期",
      content: "<p>在“处理与维护”中补全缺失的媒体创建日期。</p>",
    },
    "settings.tag_upscale": {
      name: "提高标签图片分辨率",
      content: "<p>在“处理与维护”中使用 AI 处理标签图片。模型下载和任务控制也位于此处。</p>",
    },
    "settings.history": {
      name: "更改历史",
      content: "<p>打开“数据与备份 → 更改历史与撤销”，查看已记录的编辑和可用的恢复操作。</p>",
    },
    "settings.license": {
      name: "许可证",
      content: "<p>“关于”中显示激活状态、激活密钥和设备管理。商店版本则显示相应商店的许可证。</p>",
    },
    "settings.conversion": {
      name: "永久转换",
      content: "<p>“查看与播放 → 视频播放器”中可设置转换质量和最大输出分辨率。“经济”生成较小文件，“均衡”为推荐预设，“高质量”生成较大文件。分辨率上限不会放大较小的原视频。这些选项用于永久转换，播放时自动转码有单独开关。转码缓存也可在此清除。</p>",
    },
  }
}
for (const [locale, articles] of Object.entries(settingsDocumentationUpdates)) {
  Object.assign((documentationTranslations as Record<string, Record<string, unknown>>)[locale], articles)
}

const metadataTransferDocumentation = {
  en: {
    name: 'Import and export metadata',
    content: `<p>Use this dialog to move metadata between MediaChips libraries or computers, or save it beside your media files. It transfers card data, fields (chips), tags, ratings, relationships and timeline marks. It does not copy original media, thumbnails, application settings or source connections, and does not replace a full library backup.</p>
      <h2>Export selected</h2><ol><li>Select media cards in the media list and open <b>Import and export metadata</b> from the selection actions.</li><li>On <b>Export selected</b>, download the JSON file with the <code>.mediachips.json</code> extension.</li><li>Open the destination library and import this file.</li></ol>
      <h2>Import JSON</h2><ol><li>Open <b>Settings → Sources and import → Import and export metadata</b> and choose a MediaChips JSON file (up to 50 MB) in the built-in file browser. It shows folders accessible to the MediaChips server. Import also works in an empty library.</li><li>Review the preview; it does not change the library. For every conflict, choose whether to keep current data or replace it with incoming data. Incompatible field types block import until the definitions are aligned.</li><li>Apply the import after resolving all conflicts. If relevant library data changes after the preview, refresh the preview and review the choices again.</li></ol><p>Matches use media paths and field/tag names, rather than IDs from the other library. Importing the same document again does not create duplicates. Original paths are preserved; if you move the media files, update their paths or relink them in the library.</p>
      <h2>Files beside originals</h2><p>Select media cards, open the dialog and choose JSON, XMP or NFO. Preview the paths, then write the checked files. This requires existing local originals on the server computer; cloud, NAS, HTTP and ZIP entries are unsupported. Original media stays unchanged, and existing sidecar files block writing.</p><p>JSON preserves the full MediaChips metadata. XMP and NFO expose some standard fields for other apps and include the full JSON as an extension that other apps may ignore. Import back into MediaChips uses JSON, not arbitrary XMP/NFO files.</p>
      <h2>Why are export tabs disabled?</h2><p>Opening the dialog from Settings supplies no selected cards, so only import is available. To export or write files beside originals, select cards in the media list and open the dialog there.</p>`,
  },
  ru: {
    name: 'Импорт и экспорт метаданных',
    content: `<p>Диалог позволяет перенести метаданные между библиотеками MediaChips или компьютерами, а также сохранить их рядом с медиафайлами. Переносятся данные карточек, поля (chips), теги, оценки, связи и временные метки. Оригиналы медиа, миниатюры, настройки приложения и подключения источников не копируются. Экспорт метаданных не заменяет полную резервную копию библиотеки.</p>
      <h2>Экспорт выбранного</h2><ol><li>Выберите карточки в списке медиа и откройте «Импорт и экспорт метаданных» в действиях для выбранных элементов.</li><li>На вкладке «Экспорт выбранного» скачайте JSON с расширением <code>.mediachips.json</code>.</li><li>Откройте другую библиотеку и импортируйте этот файл.</li></ol>
      <h2>Импорт JSON</h2><ol><li>Откройте «Настройки → Источники и импорт → Импорт и экспорт метаданных» и выберите JSON MediaChips размером до 50 МБ во встроенном проводнике. Он показывает папки, доступные серверу MediaChips. Импорт доступен и в пустой библиотеке.</li><li>Проверьте предварительный просмотр: он не меняет библиотеку. Для каждого конфликта выберите сохранение текущих данных или замену входящими. Несовместимые типы полей блокируют импорт, пока определения не будут согласованы.</li><li>После разрешения всех конфликтов примените импорт. Если данные библиотеки изменились после просмотра, обновите просмотр и повторно проверьте решения.</li></ol><p>Сопоставление использует пути медиа и имена полей и тегов, а не ID другой библиотеки. Повторный импорт того же документа не создаёт дубликатов. Пути оригиналов сохраняются: если вы перенесли медиафайлы, обновите пути или перепривяжите оригиналы в библиотеке.</p>
      <h2>Файлы рядом с оригиналами</h2><p>Выберите карточки медиа, откройте диалог и отметьте JSON, XMP или NFO. Просмотрите пути, затем нажмите «Записать проверенные файлы». Нужны существующие локальные оригиналы на компьютере сервера; облачные, NAS, HTTP и ZIP-источники не поддерживаются. Оригиналы не изменяются, а уже существующие файлы метаданных блокируют запись.</p><p>JSON сохраняет полные метаданные MediaChips. XMP и NFO содержат стандартные поля для других приложений и полный JSON в расширении, которое другие программы могут игнорировать. Обратный импорт в MediaChips выполняется из JSON, а не из произвольных XMP/NFO.</p>
      <h2>Почему вкладки экспорта недоступны?</h2><p>При открытии из настроек карточки не выбраны, поэтому доступен только импорт. Для экспорта или записи файлов рядом с оригиналами выберите карточки в списке медиа и откройте диалог оттуда.</p>`,
  },
  cn: {
    name: "导入与导出元数据",
    content: "<p>此对话框可在 MediaChips 资料库或计算机之间迁移元数据，也可将元数据保存在媒体文件旁。它会传输卡片数据、字段、标签、评分、关联和时间轴标记。完整备份仍需单独执行，迁移范围不包括原始媒体、缩略图、应用设置或来源连接。</p>\n      <h2>导出所选项目</h2><ol><li>在媒体列表中选中卡片，然后从所选项目的操作中打开 <b>导入与导出元数据</b>。</li><li>在 <b>导出所选项目</b> 中下载扩展名为 <code>.mediachips.json</code> 的 JSON 文件。</li><li>打开目标资料库并导入该文件。</li></ol>\n      <h2>导入 JSON</h2><ol><li>打开 <b>设置 → 来源与导入 → 导入与导出元数据</b>，在内置文件浏览器中选择不超过 50 MB 的 MediaChips JSON 文件。浏览器会显示 MediaChips 服务器可以访问的文件夹。空资料库也支持导入。</li><li>预览不会修改资料库。逐一选择保留现有数据还是用导入数据替换。字段类型不兼容时，需先统一字段定义才能导入。</li><li>解决全部冲突后执行导入。如果预览后相关数据发生变化，请刷新预览并重新检查所做选择。</li></ol><p>系统根据媒体路径和字段、标签名称匹配项目。再次导入同一文件不会生成重复项。原路径会保留。如果已移动媒体文件，请更新路径或在资料库中重新关联。</p>\n      <h2>与原文件同目录的文件</h2><p>选中媒体卡片，打开对话框并选择 JSON、XMP 或 NFO。预览路径后写入勾选的文件。服务器上必须已有本地原文件。云端、NAS、HTTP 和 ZIP 项目不支持此操作。媒体原文件会保留，已有的元数据文件会阻止写入。</p><p>JSON 保留完整的 MediaChips 元数据。XMP 和 NFO 会公开部分标准字段，并在扩展中包含完整 JSON。其他应用可能会忽略该扩展。导回 MediaChips 时，请使用 JSON 文件。</p>\n      <h2>为什么导出选项卡不可用？</h2><p>从设置打开对话框时没有选中卡片，因此只能导入。要导出或在原文件旁写入元数据，请从媒体列表选中卡片后打开对话框。</p>",
  },
  de: {
    name: "Metadaten importieren und exportieren",
    content: "<p>In diesem Dialog können Sie Metadaten zwischen MediaChips-Bibliotheken oder Computern übertragen oder neben Ihren Mediendateien speichern. Übertragen werden Kartendaten, Felder (Chips), Tags, Bewertungen, Beziehungen und Zeitmarken. Originalmedien, Vorschaubilder, App-Einstellungen und Quellverbindungen bleiben von der Übertragung ausgenommen. Für eine vollständige Sicherung verwenden Sie die Bibliotheks-Backups.</p>\n      <h2>Auswahl exportieren</h2><ol><li>Markieren Sie Karten in der Medienliste und öffnen Sie <b>Metadaten importieren und exportieren</b> über die Aktionen für die Auswahl.</li><li>Laden Sie unter <b>Auswahl exportieren</b> die JSON-Datei mit der Endung <code>.mediachips.json</code> herunter.</li><li>Öffnen Sie die Zielbibliothek und importieren Sie die Datei.</li></ol>\n      <h2>JSON importieren</h2><ol><li>Öffnen Sie <b>Einstellungen → Quellen & Import → Metadaten importieren und exportieren</b> und wählen Sie im integrierten Dateibrowser eine MediaChips-JSON-Datei mit bis zu 50 MB. Der Browser zeigt Ordner, auf die der MediaChips-Server zugreifen kann. Der Import funktioniert auch in einer leeren Bibliothek.</li><li>Prüfen Sie die Vorschau. Sie ändert die Bibliothek nicht. Wählen Sie für jeden Konflikt, ob die vorhandenen Daten beibehalten oder durch die eingehenden Daten ersetzt werden. Bei inkompatiblen Feldtypen müssen Sie vor dem Import die Felddefinitionen abgleichen.</li><li>Starten Sie den Import, sobald alle Konflikte gelöst sind. Wenn sich seit der Vorschau relevante Bibliotheksdaten geändert haben, aktualisieren Sie die Vorschau und prüfen Sie Ihre Auswahl erneut.</li></ol><p>Für den Abgleich verwendet MediaChips Medienpfade sowie Feld- und Tag-Namen. Ein erneuter Import derselben Datei erzeugt keine Duplikate. Die Pfade der Originale bleiben erhalten. Wenn Sie Dateien verschieben, aktualisieren Sie die Pfade oder verknüpfen Sie die Dateien neu.</p>\n      <h2>Dateien neben den Originalen</h2><p>Markieren Sie Medienkarten, öffnen Sie den Dialog und wählen Sie JSON, XMP oder NFO. Prüfen Sie die Pfade in der Vorschau und schreiben Sie anschließend die ausgewählten Dateien. Die Originale müssen lokal auf dem Server vorliegen. Cloud-, NAS-, HTTP- und ZIP-Einträge werden dabei nicht unterstützt. Die Originale bleiben erhalten. Bereits vorhandene Begleitdateien verhindern das Schreiben.</p><p>JSON bewahrt alle MediaChips-Metadaten. XMP und NFO stellen einige Standardfelder bereit und enthalten das vollständige JSON als Erweiterung, die andere Apps ignorieren können. Für den Import in MediaChips benötigen Sie die JSON-Datei.</p>\n      <h2>Warum sind die Exportregisterkarten deaktiviert?</h2><p>Beim Öffnen aus den Einstellungen sind keine Karten ausgewählt, daher steht nur der Import zur Verfügung. Wählen Sie zum Exportieren oder Schreiben neben den Originalen zuerst Karten in der Medienliste und öffnen Sie den Dialog von dort.</p>",
  },
  es: {
    name: "Importar y exportar metadatos",
    content: "<p>Usa este cuadro de diálogo para transferir metadatos entre bibliotecas de MediaChips o entre equipos, o para guardarlos junto a los archivos multimedia. La transferencia incluye datos de las fichas, campos, etiquetas, valoraciones, relaciones y marcas de tiempo. Quedan fuera los archivos originales, las miniaturas, los ajustes de la aplicación y las conexiones. Haz una copia de seguridad de la biblioteca si necesitas conservarla completa.</p>\n      <h2>Exportar selección</h2><ol><li>Selecciona fichas en la lista multimedia y abre <b>Importar y exportar metadatos</b> desde las acciones de la selección.</li><li>En <b>Exportar selección</b>, descarga el archivo JSON con la extensión <code>.mediachips.json</code>.</li><li>Abre la biblioteca de destino e importa ese archivo.</li></ol>\n      <h2>Importar JSON</h2><ol><li>Abre <b>Ajustes → Fuentes e importación → Importar y exportar metadatos</b> y elige un archivo JSON de MediaChips de hasta 50 MB en el explorador integrado. El explorador muestra las carpetas a las que tiene acceso el servidor de MediaChips. También puedes importar a una biblioteca vacía.</li><li>Revisa la vista previa, que no modifica la biblioteca. Para cada conflicto, elige si quieres conservar los datos actuales o sustituirlos por los importados. Si los tipos de campo no son compatibles, unifica sus definiciones antes de importar.</li><li>Aplica la importación después de resolver todos los conflictos. Si los datos de la biblioteca cambian después de abrir la vista previa, actualízala y revisa tus decisiones.</li></ol><p>La coincidencia se determina por las rutas de los archivos y los nombres de campos y etiquetas. Importar el mismo documento de nuevo no crea duplicados. Se conservan las rutas de los originales. Si has movido los archivos, actualiza sus rutas o vuelve a vincularlos en la biblioteca.</p>\n      <h2>Archivos junto a los originales</h2><p>Selecciona fichas, abre el cuadro de diálogo y elige JSON, XMP o NFO. Revisa las rutas en la vista previa y escribe los archivos seleccionados. Los originales deben existir en el servidor. Esta opción solo admite archivos locales. Si ya existe un archivo de metadatos, se bloquea la escritura. Los originales se conservan.</p><p>JSON conserva todos los metadatos de MediaChips. XMP y NFO ofrecen campos estándar para otras aplicaciones e incluyen el JSON completo como extensión, que otros programas pueden ignorar. Para importar de nuevo en MediaChips, usa el JSON.</p>\n      <h2>¿Por qué están desactivadas las pestañas de exportación?</h2><p>Al abrir el cuadro de diálogo desde Ajustes no hay fichas seleccionadas, por lo que solo puedes importar. Para exportar o escribir archivos junto a los originales, selecciona fichas en la lista multimedia y abre el cuadro de diálogo desde allí.</p>",
  },
  fr: {
    name: "Importer et exporter les métadonnées",
    content: "<p>Utilisez cette boîte de dialogue pour transférer des métadonnées entre bibliothèques MediaChips ou ordinateurs, ou pour les enregistrer à côté de vos fichiers multimédias. Le transfert porte sur les fiches, les champs, les tags, les notes, les relations et les marqueurs temporels. Les médias originaux, les vignettes, les paramètres de l’application et les connexions aux sources sont exclus. Pour sauvegarder toute la bibliothèque, utilisez la fonction de sauvegarde.</p>\n      <h2>Exporter la sélection</h2><ol><li>Sélectionnez des fiches dans la liste des médias et ouvrez <b>Importer et exporter les métadonnées</b> depuis les actions de la sélection.</li><li>Dans <b>Exporter la sélection</b>, téléchargez le fichier JSON portant l’extension <code>.mediachips.json</code>.</li><li>Ouvrez la bibliothèque de destination et importez le fichier.</li></ol>\n      <h2>Importer un JSON</h2><ol><li>Ouvrez <b>Paramètres → Sources et importation → Importer et exporter les métadonnées</b> et choisissez un fichier JSON MediaChips de 50 Mo maximum dans le navigateur intégré. Celui-ci affiche les dossiers accessibles au serveur MediaChips. L’importation fonctionne aussi dans une bibliothèque vide.</li><li>Examinez l’aperçu, qui ne modifie pas la bibliothèque. Pour chaque conflit, choisissez de conserver les données actuelles ou de les remplacer par celles à importer. En cas de types de champs incompatibles, alignez leurs définitions avant l’importation.</li><li>Lancez l’importation après avoir résolu tous les conflits. Si les données de la bibliothèque ont changé depuis l’aperçu, actualisez-le et vérifiez à nouveau vos choix.</li></ol><p>Les correspondances reposent sur les chemins des médias et les noms des champs et des tags. Réimporter le même document ne crée aucun doublon. Les chemins d’origine sont conservés. Si vous déplacez des médias, actualisez leurs chemins ou associez-les à nouveau dans la bibliothèque.</p>\n      <h2>Fichiers à côté des originaux</h2><p>Sélectionnez des fiches, ouvrez la boîte de dialogue et choisissez JSON, XMP ou NFO. Vérifiez les chemins dans l’aperçu, puis écrivez les fichiers sélectionnés. Les originaux doivent exister en local sur le serveur. Les entrées cloud, NAS, HTTP et ZIP sont exclues. Les médias d’origine sont conservés et la présence d’un fichier annexe empêche son écrasement.</p><p>JSON conserve toutes les métadonnées MediaChips. XMP et NFO exposent certains champs standard et intègrent le JSON complet dans une extension que d’autres applications peuvent ignorer. Pour réimporter dans MediaChips, utilisez le fichier JSON.</p>\n      <h2>Pourquoi les onglets d’exportation sont-ils désactivés ?</h2><p>Si vous ouvrez la boîte de dialogue depuis les paramètres, aucune fiche n’est sélectionnée et seule l’importation est disponible. Pour exporter ou écrire des fichiers à côté des originaux, sélectionnez d’abord des fiches dans la liste des médias.</p>",
  },
  ja: {
    name: "メタデータのインポートとエクスポート",
    content: "<p>このダイアログでは、MediaChips のライブラリ間やコンピューター間でメタデータを転送したり、メディアファイルと同じ場所に保存したりできます。カード情報、フィールド、タグ、評価、関連付け、タイムラインのマーカーが対象です。元のメディア、サムネイル、アプリの設定、ソースへの接続は転送されません。ライブラリ全体を保護するにはバックアップを作成してください。</p>\n      <h2>選択項目をエクスポート</h2><ol><li>メディア一覧でカードを選択し、選択項目の操作メニューから <b>メタデータのインポートとエクスポート</b> を開きます。</li><li><b>選択項目をエクスポート</b> で、拡張子が <code>.mediachips.json</code> の JSON ファイルをダウンロードします。</li><li>転送先のライブラリを開いて、このファイルをインポートします。</li></ol>\n      <h2>JSON をインポート</h2><ol><li><b>設定 → ソースとインポート → メタデータのインポートとエクスポート</b> を開き、内蔵ファイルブラウザーで 50 MB 以下の MediaChips JSON ファイルを選択します。ブラウザーには MediaChips サーバーがアクセスできるフォルダーが表示されます。空のライブラリにもインポートできます。</li><li>プレビューを確認します。この段階ではライブラリは変更されません。競合ごとに、既存のデータを保持するか、取り込むデータに置き換えるかを選択します。フィールドの種類に互換性がない場合は、定義を揃えてからインポートしてください。</li><li>すべての競合を解消してからインポートを実行します。プレビュー後に対象のデータが変更された場合は、プレビューを更新し、選択内容を再確認します。</li></ol><p>メディアのパス、フィールド名、タグ名で項目を照合します。同じファイルを再度インポートしても重複は作成されません。元ファイルのパスは保持されます。ファイルを移動した場合は、ライブラリでパスを更新するか、ファイルを再リンクします。</p>\n      <h2>元ファイルと同じ場所に保存</h2><p>カードを選択してダイアログを開き、JSON、XMP、NFO のいずれかを選びます。プレビューでパスを確認し、選択したファイルを書き込みます。サーバーにローカルの元ファイルが必要です。クラウド、NAS、HTTP、ZIP の項目には対応していません。元ファイルは保持され、既存のメタデータファイルには上書きできません。</p><p>JSON には MediaChips のメタデータがすべて保存されます。XMP と NFO は一部の標準フィールドを公開し、完全な JSON を拡張データとして含めます。他のアプリではこの拡張データが無視されることがあります。MediaChips に取り込む場合は JSON を使用します。</p>\n      <h2>エクスポートのタブが無効なのはなぜですか？</h2><p>設定から開くとカードが選択されていないため、インポートだけが利用できます。エクスポートや元ファイルと同じ場所への保存を行うには、メディア一覧でカードを選び、そこからダイアログを開いてください。</p>",
  },
  pt: {
    name: "Importar e exportar metadados",
    content: "<p>Use esta janela para transferir metadados entre bibliotecas do MediaChips ou entre computadores, ou para salvá-los ao lado dos arquivos de mídia. A transferência inclui dados dos cartões, campos, tags, avaliações, relações e marcadores da linha do tempo. Os arquivos originais, as miniaturas, as configurações do aplicativo e as conexões com as fontes ficam de fora. Use o backup para preservar a biblioteca inteira.</p>\n      <h2>Exportar seleção</h2><ol><li>Selecione cartões na lista de mídia e abra <b>Importar e exportar metadados</b> nas ações da seleção.</li><li>Em <b>Exportar seleção</b>, baixe o arquivo JSON com a extensão <code>.mediachips.json</code>.</li><li>Abra a biblioteca de destino e importe o arquivo.</li></ol>\n      <h2>Importar JSON</h2><ol><li>Abra <b>Configurações → Fontes e importação → Importar e exportar metadados</b> e selecione um arquivo JSON do MediaChips de até 50 MB no navegador integrado. Ele mostra as pastas que o servidor do MediaChips consegue acessar. Também é possível importar para uma biblioteca vazia.</li><li>Revise a prévia, que não altera a biblioteca. Para cada conflito, escolha entre manter os dados atuais ou substituí-los pelos dados a importar. Se houver campos de tipos incompatíveis, ajuste as definições antes de importar.</li><li>Aplique a importação depois de resolver todos os conflitos. Se os dados da biblioteca mudarem após a prévia, atualize-a e revise as escolhas.</li></ol><p>A correspondência usa os caminhos dos arquivos e os nomes dos campos e das tags. Importar o mesmo documento novamente não cria duplicatas. Os caminhos originais são preservados. Se você mover os arquivos, atualize os caminhos ou vincule os arquivos novamente na biblioteca.</p>\n      <h2>Arquivos ao lado dos originais</h2><p>Selecione cartões, abra a janela e escolha JSON, XMP ou NFO. Confira os caminhos na prévia e grave os arquivos selecionados. Os originais precisam existir no servidor como arquivos locais. Entradas de nuvem, NAS, HTTP e ZIP não são compatíveis. Os arquivos de mídia são preservados e arquivos de metadados existentes impedem a gravação.</p><p>JSON preserva todos os metadados do MediaChips. XMP e NFO expõem alguns campos padrão e incluem o JSON completo em uma extensão que outros aplicativos podem ignorar. Para importar de volta para o MediaChips, use o arquivo JSON.</p>\n      <h2>Por que as abas de exportação estão desativadas?</h2><p>Ao abrir a janela pelas configurações, nenhum cartão está selecionado e só é possível importar. Para exportar ou gravar arquivos ao lado dos originais, selecione cartões na lista de mídia e abra a janela por lá.</p>",
  },
}
for (const [locale, article] of Object.entries(metadataTransferDocumentation)) {
  Object.assign((documentationTranslations as Record<string, Record<string, unknown>>)[locale], {
    'settings.files.metadata_transfer': article,
  })
}

for (const [locale, articles] of Object.entries(maintenanceHelp)) {
  const catalog = (documentationTranslations as Record<string, Record<string, Record<string, unknown>>>)[locale]
  for (const [id, content] of Object.entries(articles)) {
    catalog[id] = {...catalog[id], content: `${catalog[id]?.content || ''}${content}`}
  }
}

const reorganizedDocumentationCategories: Record<string, Record<string, {name: string; content: string}>> = {
  en: {
    'settings.processing': {name: 'Media processing', content: '<p>Chapters, automatic tags, Local AI and upscale models</p>'},
    'settings.copies': {name: 'Files, paths & duplicates', content: '<p>Restore moved files, edit paths, find copies and merge duplicate cards</p>'},
  },
  pt: {
    'settings.processing': {name: 'Processamento de mídia', content: '<p>Capítulos, tags automáticas, Local AI e modelos de ampliação</p>'},
    'settings.copies': {name: 'Arquivos, caminhos e duplicatas', content: '<p>Restaure arquivos movidos, edite caminhos, encontre cópias e mescle cartões duplicados</p>'},
  },
  de: {
    'settings.processing': {name: 'Medienverarbeitung', content: '<p>Kapitel, automatische Tags, Local AI und Upscale-Modelle</p>'},
    'settings.copies': {name: 'Dateien, Pfade & Duplikate', content: '<p>Verschobene Dateien wiederherstellen, Pfade bearbeiten, Kopien suchen und doppelte Karten zusammenführen</p>'},
  },
  fr: {
    'settings.processing': {name: 'Traitement des médias', content: '<p>Chapitres, tags automatiques, Local AI et modèles d’agrandissement</p>'},
    'settings.copies': {name: 'Fichiers, chemins et doublons', content: '<p>Restaurer les fichiers déplacés, modifier les chemins, trouver des copies et fusionner les fiches en double</p>'},
  },
  ru: {
    'settings.processing': {name: 'Обработка медиа', content: '<p>Главы, автоматические теги, Local AI и модели апскейла</p>'},
    'settings.copies': {name: 'Файлы, пути и дубликаты', content: '<p>Восстановление перемещённых файлов, правка путей, поиск копий и объединение дубликатов</p>'},
  },
  es: {
    'settings.processing': {name: 'Procesamiento multimedia', content: '<p>Capítulos, etiquetas automáticas, Local AI y modelos de ampliación</p>'},
    'settings.copies': {name: 'Archivos, rutas y duplicados', content: '<p>Restaura archivos movidos, edita rutas, busca copias y combina tarjetas duplicadas</p>'},
  },
  cn: {
    'settings.processing': {name: '媒体处理', content: '<p>章节、自动标签、Local AI 和放大模型</p>'},
    'settings.copies': {name: '文件、路径与重复项', content: '<p>恢复已移动的文件、编辑路径、查找副本并合并重复卡片</p>'},
  },
  ja: {
    'settings.processing': {name: 'メディア処理', content: '<p>チャプター、自動タグ、Local AI、アップスケールモデル</p>'},
    'settings.copies': {name: 'ファイル、パス、重複', content: '<p>移動したファイルの復元、パスの編集、コピーの検索、重複カードの統合</p>'},
  },
}
for (const [locale, articles] of Object.entries(reorganizedDocumentationCategories)) {
  Object.assign((documentationTranslations as Record<string, Record<string, unknown>>)[locale], articles)
}

const fallbackLocale = 'en'

type DocumentationLocale = keyof typeof documentationTranslations

interface DocumentationItem {
  id: string
  children?: DocumentationItem[]
  [key: string]: unknown
}

const getTranslation = (locale: DocumentationLocale | string, id: string): Record<string, unknown> => {
  const catalogs = documentationTranslations as Record<string, Record<string, Record<string, unknown>>>
  return catalogs[locale]?.[id] || catalogs[fallbackLocale]?.[id] || {}
}

export const localizeDocumentation = (items: DocumentationItem[], locale: DocumentationLocale | string): DocumentationItem[] => (
  items.map((item) => {
    const translation = getTranslation(locale, item.id)

    return {
      ...item,
      ...translation,
      children: item.children ? localizeDocumentation(item.children, locale) : undefined,
    }
  })
)

export default documentationTranslations
