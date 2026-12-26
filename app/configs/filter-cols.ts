const Cols = {
  "standart": [
    {
      "param": "rating",
      "type": "number",
      "icon": "star",
      "text": "Rating",
      "textKey": "filters.sort.rating"
    },
    {
      "param": "favorite",
      "type": "boolean",
      "icon": "heart",
      "text": "Favorite",
      "textKey": "meta.sorting.favorite"
    },
    {
      "param": "bookmark",
      "type": "string",
      "icon": "bookmark",
      "text": "Bookmark",
      "textKey": "player.controls.bookmark"
    },
    {
      "param": "views",
      "type": "number",
      "icon": "eye",
      "text": "Number of views",
      "textKey": "filters.sort.views"
    },
    {
      "param": "viewedAt",
      "type": "date",
      "icon": "calendar-clock",
      "text": "Viewed date",
      "textKey": "filters.sort.viewed_date"
    },
    {
      "param": "createdAt",
      "type": "date",
      "icon": "calendar-plus",
      "text": "Date added",
      "textKey": "filters.sort.date_added"
    },
    {
      "param": "mediaCreatedAt",
      "type": "date",
      "icon": "calendar-star",
      "text": "Media created",
      "textKey": "filters.sort.media_created"
    },
    {
      "param": "updatedAt",
      "type": "date",
      "icon": "calendar-edit",
      "text": "Editing date",
      "textKey": "filters.sort.date_updated"
    },
  ],
  "metaTag": [
    {
      "param": "name",
      "type": "string",
      "icon": "alphabetical-variant",
      "text": "Name",
      "textKey": "filters.sort.name"
    },
    {
      "param": "synonyms",
      "type": "string",
      "icon": "alphabetical",
      "text": "Synonyms",
      "textKey": "filters.sort.synonyms"
    },
    {
      "param": "country",
      "type": "array",
      "icon": "flag",
      "text": "Country",
      "textKey": "meta.types.country"
    },
    {
      "param": "color",
      "type": "string",
      "icon": "palette",
      "text": "Color",
      "textKey": "settings_labels.appearance.colors"
    }
  ],
  "media": [
    {
      "param": "source",
      "type": "array",
      "icon": "server-network",
      "text": "Source",
      "textKey": "sources.catalog.source"
    },
    {
      "param": "availability",
      "type": "array",
      "icon": "cloud-check-outline",
      "text": "Availability",
      "textKey": "sources.catalog.availability"
    },
    {
      "param": "name",
      "type": "string",
      "icon": "alphabetical-variant",
      "text": "Name",
      "textKey": "filters.sort.name"
    },
    {
      "param": "path",
      "type": "string",
      "icon": "file-search",
      "text": "File path",
      "textKey": "filters.sort.file_path"
    },
    {
      "param": "filesize",
      "type": "number",
      "icon": "harddisk",
      "text": "File size",
      "textKey": "filters.sort.filesize"
    },
    {
      "param": "ext",
      "type": "array",
      "icon": "file-document-outline",
      "text": "File format",
      "textKey": "filters.sort.file_format"
    }
  ],
  "video": [
    {
      "param": "duration",
      "type": "number",
      "icon": "timer-outline",
      "text": "Duration",
      "textKey": "filters.sort.duration"
    },
    {
      "param": "time",
      "type": "number",
      "icon": "clock-outline",
      "text": "Resume time",
      "textKey": "filters.sort.resume_time"
    },
    {
      "param": "width",
      "type": "number",
      "icon": "monitor-screenshot",
      "text": "Width",
      "textKey": "filters.sort.width"
    },
    {
      "param": "height",
      "type": "number",
      "icon": "monitor-screenshot",
      "text": "Height",
      "textKey": "filters.sort.height"
    },
    {
      "param": "bitrate",
      "type": "number",
      "icon": "filmstrip",
      "text": "Bitrate",
      "textKey": "filters.sort.bitrate"
    },
    {
      "param": "fps",
      "type": "number",
      "icon": "filmstrip",
      "text": "Framerate",
      "textKey": "filters.sort.framerate"
    },
    {
      "param": "codec",
      "type": "string",
      "icon": "filmstrip",
      "text": "Codec",
      "textKey": "filters.sort.codec"
    }
  ],
  "image": [
    {
      "param": "width",
      "type": "number",
      "icon": "monitor-screenshot",
      "text": "Width",
      "textKey": "filters.sort.width"
    },
    {
      "param": "height",
      "type": "number",
      "icon": "monitor-screenshot",
      "text": "Height",
      "textKey": "filters.sort.height"
    }
  ],
  "audio": [
    {
      "param": "duration",
      "type": "number",
      "icon": "timer-outline",
      "text": "Duration",
      "textKey": "filters.sort.duration"
    },
    {
      "param": "bitrate",
      "type": "number",
      "icon": "filmstrip",
      "text": "Bitrate",
      "textKey": "filters.sort.bitrate"
    },
    {
      "param": "codec",
      "type": "string",
      "icon": "filmstrip",
      "text": "Codec",
      "textKey": "filters.sort.codec"
    }
  ],
  "comic": [
    {
      "param": "series",
      "type": "string",
      "icon": "bookshelf",
      "text": "Series",
      "textKey": "comics.series"
    },
    {
      "param": "comicWriter",
      "type": "string",
      "icon": "account-edit-outline",
      "text": "Writer",
      "textKey": "comics.writer"
    },
    {
      "param": "comicArtist",
      "type": "string",
      "icon": "draw",
      "text": "Artist",
      "textKey": "comics.artist"
    },
    {
      "param": "publisher",
      "type": "string",
      "icon": "domain",
      "text": "Publisher",
      "textKey": "comics.publisher"
    },
    {
      "param": "genre",
      "type": "string",
      "icon": "drama-masks",
      "text": "Genre",
      "textKey": "comics.genre"
    },
    {
      "param": "comicYear",
      "type": "number",
      "icon": "calendar",
      "text": "Year",
      "textKey": "comics.year"
    },
    {
      "param": "pageCount",
      "type": "number",
      "icon": "file-multiple-outline",
      "text": "Pages",
      "textKey": "comics.page_count"
    },
    {
      "param": "comicFinished",
      "type": "boolean",
      "icon": "book-check-outline",
      "text": "Finished",
      "textKey": "comics.finished"
    },
    {
      "param": "comicReadAt",
      "type": "date",
      "icon": "calendar-check",
      "text": "Last read",
      "textKey": "comics.last_read"
    }
  ]
}

export default Cols
